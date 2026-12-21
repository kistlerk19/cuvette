use axum::{Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};

use crate::{
    administration::Member,
    login::{App, Session, unavailable},
};

#[derive(Serialize, sqlx::FromRow)]
pub struct Case {
    id: String,
    reference: String,
    title: String,
    role: String,
    opened_at: String,
    #[sqlx(json)]
    members: Vec<Member>,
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
    /// Whom a membership record is about, and the role it gave them.
    member: Option<String>,
    role: Option<String>,
}

/// The join decides whose cases these are: administrators may see others, but not here.
pub async fn list(session: Session, State(app): State<App>) -> Result<Json<Vec<Case>>, StatusCode> {
    let mut transaction = session.begin(&app.pool).await.map_err(unavailable)?;
    let cases = sqlx::query_as(
        r#"select c.id::text, c.reference, c.title, m.role,
                  to_char(c.opened_at at time zone 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') as opened_at,
                  case_people(c.id) as members,
                  coalesce((
                      select json_agg(record order by record.seq) from (
                          select seq, encode(hash, 'hex') as hash,
                                 body::jsonb -> 'action' ->> 'type' as action,
                                 coalesce(a.name, body::jsonb ->> 'actor') as actor,
                                 body::jsonb ->> 'at' as at,
                                 coalesce(body::jsonb -> 'action' ->> 'name', m.name) as member,
                                 body::jsonb -> 'action' ->> 'role' as role
                          from custody_events
                          left join people a on a.subject = body::jsonb ->> 'actor'
                          left join people m on m.subject = body::jsonb -> 'action' ->> 'subject'
                          where case_id = c.id order by seq desc limit 6
                      ) record
                  ), '[]') as chain
           from cases c join case_members m on m.case_id = c.id and m.subject = current_subject()
           order by c.opened_at desc"#,
    )
    .fetch_all(&mut *transaction)
    .await
    .map_err(unavailable)?;
    Ok(Json(cases))
}
