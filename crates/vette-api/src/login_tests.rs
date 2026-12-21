//! Whole logins against a fake identity provider that can be told to lie.
//! They need Postgres, so they are ignored by default; db/test.sh runs them.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use aws_lc_rs::{
    digest::{SHA256, digest},
    rand::SystemRandom,
    signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair},
};
use axum::{
    Form, Json, Router,
    body::{Body, to_bytes},
    extract::State,
    http::{HeaderMap, Request, StatusCode, header},
    response::Response,
    routing::{get, post},
};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD as BASE64URL},
};
use clap::Parser;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use url::Url;

use crate::{
    Args, app_pool, db_options,
    login::{App, LOGIN_COOKIE, SESSION_COOKIE},
    oidc::Provider,
    router,
};

pub const ORIGIN: &str = "https://vette.test";
const SECRET: &str = "s3cret:+/% é";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Lie {
    None,
    Nonce,
    Audience,
    AuthorizedParty,
    Issuer,
    Expired,
    NoSubject,
    OtherKey,
    UnknownKey,
    PublicKeyAsSecret,
    Unsigned,
}

pub struct Idp {
    issuer: String,
    /// Who is sitting at the keyboard.
    person: Mutex<&'static str>,
    key: Vec<u8>,
    other_key: Vec<u8>,
    public: Vec<u8>,
    lie: Mutex<Lie>,
    codes: Mutex<HashMap<String, (String, String)>>,
}

fn new_key() -> Vec<u8> {
    let algorithm = &ECDSA_P256_SHA256_FIXED_SIGNING;
    EcdsaKeyPair::generate_pkcs8(algorithm, &SystemRandom::new()).unwrap().as_ref().to_vec()
}

impl Idp {
    pub async fn start() -> Arc<Self> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let key = new_key();
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &key).unwrap();
        let idp = Arc::new(Self {
            issuer: format!("http://{}", listener.local_addr().unwrap()),
            person: Mutex::new("alice"),
            public: pair.public_key().as_ref().to_vec(),
            key,
            other_key: new_key(),
            lie: Mutex::new(Lie::None),
            codes: Mutex::default(),
        });
        let routes = Router::new()
            .route("/.well-known/openid-configuration", get(Self::configuration))
            .route("/keys", get(Self::keys))
            .route("/token", post(Self::token))
            .with_state(idp.clone());
        tokio::spawn(async { axum::serve(listener, routes).await.unwrap() });
        idp
    }

    async fn configuration(State(idp): State<Arc<Self>>) -> Json<Value> {
        let issuer = &idp.issuer;
        Json(json!({
            "issuer": issuer,
            "authorization_endpoint": format!("{issuer}/authorize"),
            "token_endpoint": format!("{issuer}/token"),
            "jwks_uri": format!("{issuer}/keys"),
            "end_session_endpoint": format!("{issuer}/logout"),
        }))
    }

    async fn keys(State(idp): State<Arc<Self>>) -> Json<Value> {
        let (x, y) = idp.public[1..].split_at(32);
        let (x, y) = (BASE64URL.encode(x), BASE64URL.encode(y));
        Json(json!({ "keys": [
            { "kty": "EC", "crv": "P-256", "alg": "ES256", "use": "sig", "kid": "k1", "x": x, "y": y }
        ] }))
    }

    /// Stands in for the person typing their password at the provider.
    fn approve(&self, location: &str) -> (String, String) {
        let url: Url = location.parse().unwrap();
        let query: HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(query["redirect_uri"], format!("{ORIGIN}/api/callback"));
        assert_eq!(query["code_challenge_method"], "S256");
        let code = format!("code-{}", query["state"]);
        let login = (query["nonce"].clone(), query["code_challenge"].clone());
        self.codes.lock().unwrap().insert(code.clone(), login);
        (code, query["state"].clone())
    }

    async fn token(
        State(idp): State<Arc<Self>>,
        headers: HeaderMap,
        Form(form): Form<HashMap<String, String>>,
    ) -> Result<Json<Value>, StatusCode> {
        let basic =
            headers[header::AUTHORIZATION].to_str().unwrap().strip_prefix("Basic ").unwrap();
        let basic = String::from_utf8(STANDARD.decode(basic).unwrap()).unwrap();
        let (id, secret) = basic.split_once(':').unwrap();
        let (_, secret) = url::form_urlencoded::parse(format!("s={secret}").as_bytes())
            .into_owned()
            .next()
            .unwrap();
        let login = idp.codes.lock().unwrap().remove(&form["code"]);
        let (nonce, challenge) = login.ok_or(StatusCode::BAD_REQUEST)?;
        let answer = BASE64URL.encode(digest(&SHA256, form["code_verifier"].as_bytes()));
        if (id, secret.as_str()) != ("vette", SECRET) || answer != challenge {
            return Err(StatusCode::UNAUTHORIZED);
        }
        Ok(Json(json!({ "id_token": idp.id_token(&nonce) })))
    }

    fn id_token(&self, nonce: &str) -> String {
        let person = *self.person.lock().unwrap();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        let mut claims = json!({
            "iss": self.issuer, "aud": "vette", "azp": "vette", "sub": person,
            "name": format!("{person} example"), "preferred_username": person, "nonce": nonce, "iat": now, "exp": now + 300,
        });
        let mut header = Header::new(Algorithm::ES256);
        header.kid = Some("k1".into());
        let mut key = EncodingKey::from_ec_der(&self.key);
        let lie = *self.lie.lock().unwrap();
        match lie {
            Lie::None => {}
            Lie::Nonce => claims["nonce"] = "someone else's".into(),
            Lie::Audience => claims["aud"] = "payroll".into(),
            Lie::AuthorizedParty => claims["azp"] = "payroll".into(),
            Lie::Issuer => claims["iss"] = "https://evil.test".into(),
            Lie::Expired => claims["exp"] = (now - 300).into(),
            Lie::NoSubject => drop(claims.as_object_mut().unwrap().remove("sub")),
            Lie::OtherKey => key = EncodingKey::from_ec_der(&self.other_key),
            Lie::UnknownKey => header.kid = Some("k2".into()),
            Lie::PublicKeyAsSecret => {
                header.alg = Algorithm::HS256;
                key = EncodingKey::from_secret(&self.public).unwrap();
            }
            Lie::Unsigned => {
                let part = |value: Value| BASE64URL.encode(value.to_string());
                return format!(
                    "{}.{}.",
                    part(json!({ "alg": "none", "kid": "k1" })),
                    part(claims)
                );
            }
        }
        encode(&header, &claims, &key).unwrap()
    }
}

pub struct Browser {
    app: App,
    pub cookies: HashMap<String, String>,
}

impl Browser {
    pub fn new(idp: &Idp) -> Self {
        let pool = app_pool(options());
        let oidc = Provider::new(idp.issuer.clone(), "vette".into(), SECRET.into(), ORIGIN.into())
            .unwrap();
        let app = App { pool, oidc: Arc::new(oidc), origin: ORIGIN.into() };
        Self { app, cookies: HashMap::new() }
    }

    /// A browser in which `person` has signed in.
    pub async fn of(person: &'static str, idp: &Idp) -> Self {
        *idp.person.lock().unwrap() = person;
        let mut browser = Self::new(idp);
        assert_eq!(browser.sign_in(idp).await, "/");
        browser
    }

    async fn send(&mut self, method: &str, path: &str, origin: Option<&str>) -> Response {
        self.request(method, path, origin, Body::empty()).await
    }

    /// A change made by Vette's own page.
    pub async fn change(&mut self, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        let response = self.request(method, path, Some(ORIGIN), body.to_string().into()).await;
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 65536).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or_default())
    }

    async fn request(
        &mut self,
        method: &str,
        path: &str,
        origin: Option<&str>,
        body: Body,
    ) -> Response {
        let cookies: Vec<_> = self.cookies.iter().map(|(k, v)| format!("{k}={v}")).collect();
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::COOKIE, cookies.join("; "));
        if let Some(origin) = origin {
            request = request.header(header::ORIGIN, origin);
        }
        let request = request.body(body).unwrap();
        let response = router(self.app.clone()).oneshot(request).await.unwrap();
        for cookie in response.headers().get_all(header::SET_COOKIE) {
            let cookie = cookie.to_str().unwrap();
            assert!(cookie.contains("; HttpOnly") && cookie.contains("; Secure"), "{cookie}");
            assert!(cookie.contains("; Path=/") && !cookie.contains("Domain"), "{cookie}");
            let (name, value) = cookie.split(';').next().unwrap().split_once('=').unwrap();
            if value.is_empty() {
                self.cookies.remove(name);
            } else {
                self.cookies.insert(name.into(), value.into());
            }
        }
        response
    }

    pub async fn get(&mut self, path: &str) -> Response {
        self.send("GET", path, None).await
    }

    /// Goes to the provider and returns the address it sends the browser back to.
    async fn start_login(&mut self, idp: &Idp) -> String {
        let response = self.get("/api/login").await;
        let (code, state) = idp.approve(location(&response));
        format!("/api/callback?code={code}&state={state}")
    }

    async fn sign_in(&mut self, idp: &Idp) -> String {
        let back = self.start_login(idp).await;
        location(&self.get(&back).await).to_owned()
    }
}

fn options() -> sqlx::postgres::PgConnectOptions {
    db_options(&Args::parse_from(["vette-api", "migrate"])).unwrap()
}

/// Not limited to the application's role, for arranging and inspecting state.
pub async fn owner() -> PgPool {
    PgPool::connect_with(options()).await.unwrap()
}

fn location(response: &Response) -> &str {
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    response.headers()[header::LOCATION].to_str().unwrap()
}

pub async fn body(response: Response) -> Value {
    serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap()
}

#[tokio::test]
#[ignore = "needs Postgres"]
async fn signs_in_and_out() {
    let idp = Idp::start().await;
    let mut browser = Browser::new(&idp);
    assert_eq!(browser.get("/api/me").await.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(browser.sign_in(&idp).await, "/");
    assert!(!browser.cookies.contains_key(LOGIN_COOKIE));

    let me = browser.get("/api/me").await;
    assert_eq!(me.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(
        body(me).await,
        json!({ "subject": "alice", "name": "alice example", "administrator": false })
    );

    let stolen = browser.cookies.clone();
    let response = browser.send("POST", "/api/logout", Some(ORIGIN)).await;
    let next = body(response).await;
    assert_eq!(next["url"], format!("{}/logout", idp.issuer));
    assert_eq!(next["fields"][1][0], "id_token_hint");
    assert_eq!(next["fields"][1][1].as_str().unwrap().split('.').count(), 3);
    assert!(browser.cookies.is_empty());
    browser.cookies = stolen;
    assert_eq!(browser.get("/api/me").await.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
#[ignore = "needs Postgres"]
async fn refuses_every_forged_token() {
    let idp = Idp::start().await;
    for lie in [
        Lie::Nonce,
        Lie::Audience,
        Lie::AuthorizedParty,
        Lie::Issuer,
        Lie::Expired,
        Lie::NoSubject,
        Lie::OtherKey,
        Lie::UnknownKey,
        Lie::PublicKeyAsSecret,
        Lie::Unsigned,
    ] {
        *idp.lie.lock().unwrap() = lie;
        let mut browser = Browser::new(&idp);
        assert_eq!(browser.sign_in(&idp).await, "/?login_failed", "{lie:?}");
        assert!(browser.cookies.is_empty(), "{lie:?}");
    }
}

#[tokio::test]
#[ignore = "needs Postgres"]
async fn login_answers_work_once_and_only_in_the_browser_that_asked() {
    let idp = Idp::start().await;
    let mut victim = Browser::new(&idp);
    let mut attacker = Browser::new(&idp);

    // Login CSRF: the attacker's answer is delivered to someone else.
    let answer = attacker.start_login(&idp).await;
    assert_eq!(location(&victim.get(&answer).await), "/?login_failed");
    victim.start_login(&idp).await;
    assert_eq!(location(&victim.get(&answer).await), "/?login_failed");

    let answer = victim.start_login(&idp).await;
    let before = victim.cookies.clone();
    assert_eq!(location(&victim.get(&answer).await), "/");
    victim.cookies = before;
    assert_eq!(location(&victim.get(&answer).await), "/?login_failed", "replayed");
}

#[tokio::test]
#[ignore = "needs Postgres"]
async fn sessions_expire_and_are_stored_only_as_hashes() {
    let idp = Idp::start().await;
    let owner = owner().await;
    for column in
        ["last_seen_at = now() - interval '15 minutes'", "created_at = now() - interval '12 hours'"]
    {
        let mut browser = Browser::new(&idp);
        browser.sign_in(&idp).await;
        assert_eq!(browser.get("/api/me").await.status(), StatusCode::OK);
        let token = browser.cookies[SESSION_COOKIE].clone();
        let hash = digest(&SHA256, token.as_bytes()).as_ref().to_vec();
        let update = format!("update sessions set {column} where token_hash = $1");
        let updated =
            sqlx::query(sqlx::AssertSqlSafe(update)).bind(hash).execute(&owner).await.unwrap();
        assert_eq!(updated.rows_affected(), 1);
        assert_eq!(browser.get("/api/me").await.status(), StatusCode::UNAUTHORIZED, "{column}");
    }
}

#[tokio::test]
#[ignore = "needs Postgres"]
async fn other_sites_cannot_sign_people_out() {
    let idp = Idp::start().await;
    let mut browser = Browser::new(&idp);
    browser.sign_in(&idp).await;
    for origin in [None, Some("https://evil.test"), Some("null")] {
        let response = browser.send("POST", "/api/logout", origin).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }
    assert_eq!(browser.get("/api/me").await.status(), StatusCode::OK);
}

#[tokio::test]
#[ignore = "needs Postgres"]
async fn people_see_only_their_own_cases() {
    let idp = Idp::start().await;
    sqlx::raw_sql(
        "insert into cases (id, reference, title) values
             ('00000000-0000-0000-0000-00000000000a', 'L-1', 'Hers'),
             ('00000000-0000-0000-0000-00000000000b', 'L-2', 'Not hers');
         insert into case_members values
             ('00000000-0000-0000-0000-00000000000a', 'alice', 'lead'),
             ('00000000-0000-0000-0000-00000000000b', 'bob', 'lead');",
    )
    .execute(&owner().await)
    .await
    .unwrap();
    let mut browser = Browser::new(&idp);
    assert_eq!(browser.get("/api/cases").await.status(), StatusCode::UNAUTHORIZED);
    browser.sign_in(&idp).await;
    let cases = body(browser.get("/api/cases").await).await;
    let own: Vec<_> = cases.as_array().unwrap().iter().filter(|c| c["role"] == "lead").collect();
    assert_eq!(own.len(), 1);
    assert_eq!((&own[0]["reference"], &own[0]["title"]), (&json!("L-1"), &json!("Hers")));
    assert_eq!(own[0]["chain"], json!([]));
    assert!(!cases.to_string().contains("Not hers"));

    // db/test.sh loaded a ledger for T-1, where alice is an analyst.
    let recorded = cases.as_array().unwrap().iter().find(|c| c["reference"] == "T-1").unwrap();
    let actions: Vec<_> =
        recorded["chain"].as_array().unwrap().iter().map(|r| &r["action"]).collect();
    assert_eq!(actions, ["case_opened", "evidence_ingested", "evidence_ingested"]);
    assert_eq!(recorded["chain"][2]["hash"].as_str().unwrap().len(), 64);
}
