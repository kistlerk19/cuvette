mod administration;
#[cfg(test)]
mod administration_tests;
mod administrators;
mod cases;
mod login;
#[cfg(test)]
mod login_tests;
mod oidc;

use std::{
    fs,
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use clap::{Parser, Subcommand};
use login::App;
use oidc::Provider;
use serde_json::{Value, json};
use sqlx::{
    Executor, PgPool,
    postgres::{PgConnectOptions, PgPoolOptions, PgSslMode},
};
use url::Url;

#[derive(Parser)]
#[command(version)]
struct Args {
    #[arg(long, env = "VETTE_DB_HOST", default_value = "127.0.0.1")]
    db_host: String,
    #[arg(long, env = "VETTE_DB_PORT", default_value_t = 5432)]
    db_port: u16,
    #[arg(long, env = "VETTE_DB_NAME", default_value = "vette")]
    db_name: String,
    #[arg(long, env = "VETTE_DB_USER", default_value = "vette")]
    db_user: String,
    /// A file rather than a value: arguments and environments leak into process
    /// listings, crash dumps and logs.
    #[arg(long, env = "VETTE_DB_PASSWORD_FILE")]
    db_password_file: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Apply database migrations
    Migrate,
    /// Appoint the people who open cases. Needs the database password, not a login
    Administrator {
        #[command(subcommand)]
        change: administrators::Change,
    },
    /// Run the HTTP API
    Serve {
        #[arg(long, env = "VETTE_LISTEN", default_value = "127.0.0.1:8080")]
        listen: SocketAddr,
        #[command(flatten)]
        login: LoginArgs,
    },
}

#[derive(clap::Args)]
struct LoginArgs {
    /// Address people type into the browser
    #[arg(long, env = "VETTE_PUBLIC_URL")]
    public_url: Url,
    /// Issuer exactly as the identity provider spells it
    #[arg(long, env = "VETTE_OIDC_ISSUER")]
    oidc_issuer: String,
    #[arg(long, env = "VETTE_OIDC_CLIENT_ID", default_value = "vette")]
    oidc_client_id: String,
    #[arg(long, env = "VETTE_OIDC_CLIENT_SECRET_FILE")]
    oidc_client_secret_file: PathBuf,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt().init();
    let args = Args::parse();
    let options = db_options(&args)?;
    match args.command {
        Command::Migrate => {
            let pool = PgPool::connect_with(options).await.context("connecting to Postgres")?;
            sqlx::migrate!("../../db/migrations").run(&pool).await?;
        }
        Command::Administrator { change } => {
            let pool = PgPool::connect_with(options).await.context("connecting to Postgres")?;
            administrators::run(change, &pool).await?;
        }
        Command::Serve { listen, login } => {
            ensure!(
                listen.ip().is_loopback(),
                "refusing to listen on {listen}: the API has no TLS; put a TLS proxy on this machine"
            );
            let app = app(app_pool(options), login)?;
            let listener = tokio::net::TcpListener::bind(listen).await?;
            tracing::info!(%listen, "listening");
            axum::serve(listener, router(app))
                .with_graceful_shutdown(async {
                    let _ = tokio::signal::ctrl_c().await;
                })
                .await?;
        }
    }
    Ok(())
}

fn read_secret(path: &Path) -> Result<String> {
    let secret = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(secret.trim_end().to_owned())
}

fn app(pool: PgPool, args: LoginArgs) -> Result<App> {
    oidc::require_secure(&args.public_url)?;
    let origin = args.public_url.origin().ascii_serialization();
    let secret = read_secret(&args.oidc_client_secret_file)?;
    let oidc = Provider::new(args.oidc_issuer, args.oidc_client_id, secret, origin.clone())?;
    Ok(App { pool, oidc: Arc::new(oidc), origin })
}

fn db_options(args: &Args) -> Result<PgConnectOptions> {
    let password = read_secret(&args.db_password_file)?;
    let local = matches!(args.db_host.as_str(), "127.0.0.1" | "::1" | "localhost");
    Ok(PgConnectOptions::new()
        .host(&args.db_host)
        .port(args.db_port)
        .database(&args.db_name)
        .username(&args.db_user)
        .password(&password)
        .ssl_mode(if local { PgSslMode::Prefer } else { PgSslMode::VerifyFull }))
}

/// Request handling never runs as the schema owner, which bypasses row-level security.
fn app_pool(options: PgConnectOptions) -> PgPool {
    PgPoolOptions::new()
        .acquire_timeout(Duration::from_secs(2))
        .after_connect(|connection, _| {
            Box::pin(async move {
                connection.execute("set role vette_app").await?;
                Ok(())
            })
        })
        .connect_lazy_with(options)
}

fn router(app: App) -> Router {
    login::routes(&app)
        .route("/healthz", get(|| async { Json(json!({ "status": "ok" })) }))
        .route("/readyz", get(ready))
        .with_state(app)
}

async fn ready(State(app): State<App>) -> (StatusCode, Json<Value>) {
    // Reads a real table, so a missing migration or grant also counts as not ready.
    match sqlx::query("select from cases limit 1").execute(&app.pool).await {
        Ok(_) => (StatusCode::OK, Json(json!({ "status": "ok" }))),
        Err(error) => {
            tracing::error!(%error, "readiness check failed");
            (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "status": "database unavailable" })))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;

    async fn status(path: &str) -> StatusCode {
        let unreachable = PgConnectOptions::new().host("127.0.0.1").port(1);
        let oidc = Provider::new("http://127.0.0.1:1".into(), "".into(), "".into(), "".into());
        let app = App {
            pool: app_pool(unreachable),
            oidc: Arc::new(oidc.unwrap()),
            origin: String::new(),
        };
        let request = Request::get(path).body(Body::empty()).unwrap();
        router(app).oneshot(request).await.unwrap().status()
    }

    #[tokio::test]
    async fn liveness_does_not_depend_on_the_database_but_readiness_does() {
        assert_eq!(status("/healthz").await, StatusCode::OK);
        assert_eq!(status("/readyz").await, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(status("/api/me").await, StatusCode::UNAUTHORIZED);
    }
}
