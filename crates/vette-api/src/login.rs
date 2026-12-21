//! Login, logout and sessions. The browser holds one random cookie; everything
//! it stands for stays in the database.

use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use aws_lc_rs::digest::{SHA256, digest};
use axum::{
    Json, Router,
    extract::{FromRequestParts, Query, Request, State},
    http::{HeaderValue, Method, StatusCode, header, request::Parts},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post, put},
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Postgres, Transaction};

use crate::{
    administration, cases,
    oidc::{Attempt, Identity, Logout, Provider, random_token},
};

/// Browsers accept `__Host-` cookies only over a secure connection, for this
/// exact host, so a neighbouring site cannot plant one.
pub const SESSION_COOKIE: &str = "__Host-vette-session";
pub const LOGIN_COOKIE: &str = "__Host-vette-login";
const LOGIN_FAILED: &str = "/?login_failed";

#[derive(Clone)]
pub struct App {
    pub pool: PgPool,
    pub oidc: Arc<Provider>,
    pub origin: String,
}

pub fn routes(app: &App) -> Router<App> {
    Router::new()
        .route("/api/login", get(login))
        .route("/api/callback", get(callback))
        .route("/api/logout", post(logout))
        .route("/api/me", get(me))
        .route("/api/cases", get(cases::list).post(administration::open))
        .route(
            "/api/cases/{id}/members/{subject}",
            put(administration::set_member).delete(administration::remove_member),
        )
        .route("/api/people", get(administration::people))
        .route("/api/administration/cases", get(administration::overview))
        .layer(middleware::from_fn_with_state(app.clone(), protect))
}

/// Refuses changes requested by other sites, and keeps answers out of caches.
async fn protect(State(app): State<App>, request: Request, next: Next) -> Response {
    let safe = matches!(*request.method(), Method::GET | Method::HEAD);
    let origin = request.headers().get(header::ORIGIN);
    if !safe && origin.is_none_or(|origin| origin != app.origin.as_str()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(request).await;
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn cookie(name: &'static str, value: String, same_site: SameSite) -> Cookie<'static> {
    Cookie::build((name, value)).path("/").secure(true).http_only(true).same_site(same_site).build()
}

fn hash(token: &str) -> Vec<u8> {
    digest(&SHA256, token.as_bytes()).as_ref().to_vec()
}

async fn login(State(app): State<App>, jar: CookieJar) -> Response {
    match begin(&app).await {
        // Lax, because the browser comes back from another site.
        Ok((token, url)) => {
            (jar.add(cookie(LOGIN_COOKIE, token, SameSite::Lax)), Redirect::to(&url))
                .into_response()
        }
        Err(error) => {
            tracing::error!("login could not start: {error:#}");
            Redirect::to(LOGIN_FAILED).into_response()
        }
    }
}

async fn begin(app: &App) -> Result<(String, String)> {
    let attempt = Attempt::new()?;
    let url = app.oidc.authorize_url(&attempt).await?;
    let token = random_token()?;
    sqlx::query("delete from login_attempts where created_at < now() - interval '10 minutes'")
        .execute(&app.pool)
        .await?;
    sqlx::query(
        "insert into login_attempts (token_hash, state, nonce, verifier) values ($1, $2, $3, $4)",
    )
    .bind(hash(&token))
    .bind(&attempt.state)
    .bind(&attempt.nonce)
    .bind(&attempt.verifier)
    .execute(&app.pool)
    .await?;
    Ok((token, url))
}

#[derive(Deserialize)]
struct Answer {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

async fn callback(
    State(app): State<App>,
    jar: CookieJar,
    Query(answer): Query<Answer>,
) -> (CookieJar, Redirect) {
    let token = jar.get(LOGIN_COOKIE).map(|cookie| cookie.value().to_owned());
    let jar = jar.remove(cookie(LOGIN_COOKIE, String::new(), SameSite::Lax));
    match finish(&app, token, answer).await {
        Ok((session, identity)) => {
            tracing::info!(subject = ?identity.subject, "signed in");
            // Strict works here: only the page's own requests need the session.
            (jar.add(cookie(SESSION_COOKIE, session, SameSite::Strict)), Redirect::to("/"))
        }
        Err(error) => {
            tracing::warn!("login refused: {error:#}");
            (jar, Redirect::to(LOGIN_FAILED))
        }
    }
}

async fn finish(app: &App, token: Option<String>, answer: Answer) -> Result<(String, Identity)> {
    let token = token.context("no login was started in this browser")?;
    // Deleting while reading makes every attempt usable once.
    let (state, nonce, verifier): (String, String, String) = sqlx::query_as(
        "delete from login_attempts
         where token_hash = $1 and created_at > now() - interval '10 minutes'
         returning state, nonce, verifier",
    )
    .bind(hash(&token))
    .fetch_optional(&app.pool)
    .await?
    .context("login attempt is unknown, used or expired")?;
    ensure!(answer.state.as_deref() == Some(&state), "answer belongs to a different login");
    ensure!(answer.error.is_none(), "identity provider said {:?}", answer.error);
    let code = answer.code.context("identity provider sent no code")?;
    let identity = app.oidc.exchange(&code, &Attempt { state, nonce, verifier }).await?;

    let session = random_token()?;
    sqlx::query(
        "delete from sessions where last_seen_at < now() - interval '15 minutes'
         or created_at < now() - interval '12 hours'",
    )
    .execute(&app.pool)
    .await?;
    sqlx::query(
        "insert into sessions (token_hash, subject, name, id_token) values ($1, $2, $3, $4)",
    )
    .bind(hash(&session))
    .bind(&identity.subject)
    .bind(&identity.name)
    .bind(&identity.id_token)
    .execute(&app.pool)
    .await?;

    // Whoever has signed in can be put on a case.
    let mut transaction = begin_as(&identity.subject, &app.pool).await?;
    sqlx::query(
        "insert into people (subject, username, name) values ($1, $2, $3)
         on conflict (subject) do update
         set username = excluded.username, name = excluded.name, last_seen_at = now()",
    )
    .bind(&identity.subject)
    .bind(&identity.username)
    .bind(&identity.name)
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok((session, identity))
}

async fn logout(
    State(app): State<App>,
    jar: CookieJar,
) -> Result<(CookieJar, Json<Option<Logout>>), StatusCode> {
    let mut id_token = None;
    if let Some(token) = jar.get(SESSION_COOKIE) {
        id_token =
            sqlx::query_scalar("delete from sessions where token_hash = $1 returning id_token")
                .bind(hash(token.value()))
                .fetch_optional(&app.pool)
                .await
                .map_err(unavailable)?;
    }
    let next = match id_token {
        Some(id_token) => app.oidc.logout(id_token).await,
        None => None,
    };
    let jar = jar.remove(cookie(SESSION_COOKIE, String::new(), SameSite::Strict));
    Ok((jar, Json(next)))
}

#[derive(Serialize)]
struct Me {
    #[serde(flatten)]
    session: Session,
    administrator: bool,
}

async fn me(session: Session, State(app): State<App>) -> Result<Json<Me>, StatusCode> {
    let mut transaction = session.begin(&app.pool).await.map_err(unavailable)?;
    let administrator =
        administration::is_administrator(&mut transaction).await.map_err(unavailable)?;
    Ok(Json(Me { session, administrator }))
}

/// Row-level security treats everything in this transaction as asked by `subject`.
async fn begin_as(subject: &str, pool: &PgPool) -> sqlx::Result<Transaction<'static, Postgres>> {
    let mut transaction = pool.begin().await?;
    sqlx::query("select set_config('vette.subject', $1, true)")
        .bind(subject)
        .execute(&mut *transaction)
        .await?;
    Ok(transaction)
}

/// Proof that a request comes from someone signed in. Handlers that take it
/// cannot run without a live session.
#[derive(Serialize, sqlx::FromRow)]
pub struct Session {
    pub subject: String,
    pub name: String,
}

impl Session {
    /// The only way to read case data: row-level security shows this person's
    /// cases inside the transaction, and nothing outside it.
    pub async fn begin(&self, pool: &PgPool) -> sqlx::Result<Transaction<'static, Postgres>> {
        begin_as(&self.subject, pool).await
    }
}

impl FromRequestParts<App> for Session {
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, StatusCode> {
        let jar = CookieJar::from_headers(&parts.headers);
        let token = jar.get(SESSION_COOKIE).ok_or(StatusCode::UNAUTHORIZED)?;
        // The limits NIST SP 800-63B sets for its highest assurance level:
        // 15 minutes idle, 12 hours in total.
        sqlx::query_as(
            "update sessions set last_seen_at = now()
             where token_hash = $1
               and last_seen_at > now() - interval '15 minutes'
               and created_at > now() - interval '12 hours'
             returning subject, name",
        )
        .bind(hash(token.value()))
        .fetch_optional(&app.pool)
        .await
        .map_err(unavailable)?
        .ok_or(StatusCode::UNAUTHORIZED)
    }
}

pub fn unavailable(error: sqlx::Error) -> StatusCode {
    tracing::error!(%error, "database request failed");
    StatusCode::SERVICE_UNAVAILABLE
}
