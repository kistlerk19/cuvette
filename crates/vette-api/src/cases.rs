use axum::{Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};

use crate::login::{App, Session, unavailable};

#[derive(Serialize, sqlx::FromRow)]
pub struct Case {
    id: String,
    reference: String,
    title: String,
    role: String,
    opened_at: String,
    /// The newest custody records, oldest first. The last hash vouches for every
    /// record before it.
    #[sqlx(json)]
    chain: Vec<Record>,
}

#[derive(Serialize, Deserialize)]
struct Record {
    seq: i64,
    hash: String,
    action: String,
    actor: String,
    at: String,
}

/// Has no filter of its own: the database only returns the caller's cases.
pub async fn list(session: Session, State(app): State<App>) -> Result<Json<Vec<Case>>, StatusCode> {
    let mut transaction = session.begin(&app.pool).await.map_err(unavailable)?;
    let cases = sqlx::query_as(
        r#"select c.id::text, c.reference, c.title, m.role,
                  to_char(c.opened_at at time zone 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') as opened_at,
                  coalesce((
                      select json_agg(record order by record.seq) from (
                          select seq, encode(hash, 'hex') as hash,
                                 body::jsonb -> 'action' ->> 'type' as action,
                                 body::jsonb ->> 'actor' as actor,
                                 body::jsonb ->> 'at' as at
                          from custody_events where case_id = c.id order by seq desc limit 6
                      ) record
                  ), '[]') as chain
           from cases c join case_members m on m.case_id = c.id
           order by c.opened_at desc"#,
    )
    .fetch_all(&mut *transaction)
    .await
    .map_err(unavailable)?;
    Ok(Json(cases))
}
