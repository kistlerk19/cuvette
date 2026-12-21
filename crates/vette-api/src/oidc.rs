//! OpenID Connect authorization code flow with PKCE.
//!
//! Built on jsonwebtoken with AWS-LC because the openidconnect crate verifies
//! tokens with libraries that are not FIPS validated.

use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use aws_lc_rs::{
    digest::{SHA256, digest},
    rand,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as BASE64URL};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header, jwk::JwkSet};
use reqwest::{Client, redirect::Policy};
use serde::{Deserialize, Serialize};
use tokio::sync::OnceCell;
use url::{Url, form_urlencoded};

/// Never HMAC: accepting it would let a public key be used as a signing secret.
const ALGORITHMS: [Algorithm; 8] = [
    Algorithm::RS256,
    Algorithm::RS384,
    Algorithm::RS512,
    Algorithm::PS256,
    Algorithm::PS384,
    Algorithm::PS512,
    Algorithm::ES256,
    Algorithm::ES384,
];

pub struct Provider {
    http: Client,
    issuer: String,
    client_id: String,
    client_secret: String,
    origin: String,
    metadata: OnceCell<Metadata>,
}

#[derive(Deserialize)]
struct Metadata {
    issuer: String,
    authorization_endpoint: Url,
    token_endpoint: Url,
    jwks_uri: Url,
    end_session_endpoint: Option<Url>,
}

/// Values that tie the provider's answer to the browser that asked.
pub struct Attempt {
    pub state: String,
    pub nonce: String,
    pub verifier: String,
}

pub struct Identity {
    pub subject: String,
    pub username: String,
    pub name: String,
    pub id_token: String,
}

/// A form for the browser to post. A link would put the token, and so the
/// person's identity, into browser history and proxy logs.
#[derive(Serialize)]
pub struct Logout {
    pub url: Url,
    pub fields: [(&'static str, String); 3],
}

#[derive(Deserialize)]
struct Tokens {
    id_token: String,
}

#[derive(Deserialize)]
struct Claims {
    sub: String,
    nonce: Option<String>,
    azp: Option<String>,
    name: Option<String>,
    preferred_username: Option<String>,
}

pub fn random_token() -> Result<String> {
    let mut bytes = [0; 32];
    rand::fill(&mut bytes).ok().context("system random generator failed")?;
    Ok(BASE64URL.encode(bytes))
}

/// Plain HTTP is only acceptable when the traffic never leaves the machine.
pub fn require_secure(url: &Url) -> Result<()> {
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    ensure!(url.scheme() == "https" || (url.scheme() == "http" && local), "{url} must use https");
    Ok(())
}

impl Attempt {
    pub fn new() -> Result<Self> {
        Ok(Self { state: random_token()?, nonce: random_token()?, verifier: random_token()? })
    }
}

impl Provider {
    pub fn new(
        issuer: String,
        client_id: String,
        client_secret: String,
        origin: String,
    ) -> Result<Self> {
        require_secure(&issuer.parse().context("OIDC issuer")?)?;
        let http =
            Client::builder().redirect(Policy::none()).timeout(Duration::from_secs(10)).build()?;
        Ok(Self { http, issuer, client_id, client_secret, origin, metadata: OnceCell::new() })
    }

    fn redirect_uri(&self) -> String {
        format!("{}/api/callback", self.origin)
    }

    /// Fetched on first use, so the API can start while the provider is down.
    async fn metadata(&self) -> Result<&Metadata> {
        self.metadata
            .get_or_try_init(|| async {
                let url = format!(
                    "{}/.well-known/openid-configuration",
                    self.issuer.trim_end_matches('/')
                );
                let response = self.http.get(url).send().await?.error_for_status()?;
                let metadata: Metadata = response.json().await?;
                ensure!(
                    metadata.issuer == self.issuer,
                    "provider calls itself {:?}",
                    metadata.issuer
                );
                for url in
                    [&metadata.authorization_endpoint, &metadata.token_endpoint, &metadata.jwks_uri]
                {
                    require_secure(url)?;
                }
                Ok(metadata)
            })
            .await
            .context("reading the identity provider's configuration")
    }

    pub async fn authorize_url(&self, attempt: &Attempt) -> Result<String> {
        let mut url = self.metadata().await?.authorization_endpoint.clone();
        let challenge = BASE64URL.encode(digest(&SHA256, attempt.verifier.as_bytes()));
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", &self.client_id)
            .append_pair("redirect_uri", &self.redirect_uri())
            .append_pair("scope", "openid profile")
            .append_pair("state", &attempt.state)
            .append_pair("nonce", &attempt.nonce)
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256");
        Ok(url.into())
    }

    pub async fn exchange(&self, code: &str, attempt: &Attempt) -> Result<Identity> {
        let metadata = self.metadata().await?;
        // RFC 6749 section 2.3.1: both parts are form-encoded before Basic auth.
        let encode =
            |value: &str| form_urlencoded::byte_serialize(value.as_bytes()).collect::<String>();
        let tokens: Tokens = self
            .http
            .post(metadata.token_endpoint.clone())
            .basic_auth(encode(&self.client_id), Some(encode(&self.client_secret)))
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", &self.redirect_uri()),
                ("code_verifier", &attempt.verifier),
            ])
            .send()
            .await?
            .error_for_status()
            .context("exchanging the login code")?
            .json()
            .await?;
        // Read every time: logins are rare and the provider may rotate its keys.
        let keys = self.http.get(metadata.jwks_uri.clone()).send().await?.error_for_status()?;
        self.verify(&tokens.id_token, &keys.json().await?, &attempt.nonce)
    }

    fn verify(&self, token: &str, keys: &JwkSet, nonce: &str) -> Result<Identity> {
        let header = decode_header(token)?;
        ensure!(ALGORITHMS.contains(&header.alg), "token algorithm {:?} not allowed", header.alg);
        let key = match (&header.kid, keys.keys.as_slice()) {
            (Some(kid), _) => keys.find(kid).context("token signed with an unknown key")?,
            (None, [only]) => only,
            (None, _) => bail!("token does not say which key signed it"),
        };
        let mut validation = Validation::new(header.alg);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        validation.set_issuer(&[&self.issuer]);
        validation.set_audience(&[&self.client_id]);
        validation.validate_nbf = true;
        let claims = decode::<Claims>(token, &DecodingKey::from_jwk(key)?, &validation)?.claims;
        ensure!(claims.nonce.as_deref() == Some(nonce), "token belongs to a different login");
        ensure!(
            claims.azp.is_none_or(|azp| azp == self.client_id),
            "token was issued to a different application"
        );
        let given = |claim: Option<String>| claim.filter(|text| !text.trim().is_empty());
        let username = given(claims.preferred_username).unwrap_or_else(|| claims.sub.clone());
        let name = given(claims.name).unwrap_or_else(|| username.clone());
        Ok(Identity { subject: claims.sub, username, name, id_token: token.to_owned() })
    }

    /// Ends the provider's own session as well. Without the token the provider asks
    /// for confirmation, and people walk away from that question still signed in.
    pub async fn logout(&self, id_token: String) -> Option<Logout> {
        let url = self.metadata().await.ok()?.end_session_endpoint.clone()?;
        let fields = [
            ("client_id", self.client_id.clone()),
            ("id_token_hint", id_token),
            ("post_logout_redirect_uri", format!("{}/", self.origin)),
        ];
        Some(Logout { url, fields })
    }
}
