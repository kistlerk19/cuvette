//! Opening cases and changing who is on them. Both are custody records: the database
//! makes the change while it accepts the record, and it alone decides who may.
//! See docs/case-administration.md.

use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{Postgres, Transaction, types::Json as Column};
use uuid::Uuid;
use vette_core::{Action, Head, Record, Role};

use crate::login::{App, Session, unavailable};

/// Records are permanent, so a pasted document must not end up in one.
const LONGEST: usize = 200;

/// Why a change was not made, as a code the interface turns into a sentence.
#[derive(Debug)]
pub struct Refusal(StatusCode, &'static str);

const NOT_FOUND: Refusal = Refusal(StatusCode::NOT_FOUND, "not_found");
const UNKNOWN_PERSON: Refusal = Refusal(StatusCode::NOT_FOUND, "unknown_person");
const ALREADY_MEMBER: Refusal = Refusal(StatusCode::CONFLICT, "already_member");

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

/// The rules live in db/migrations/0003_case_administration.sql; this only names them.
impl From<sqlx::Error> for Refusal {
    fn from(error: sqlx::Error) -> Self {
        let refusal = error.as_database_error().and_then(|refused| {
            Some(match (refused.code()?.as_ref(), refused.constraint()) {
                ("42501", _) => Self(StatusCode::FORBIDDEN, "forbidden"),
                ("23001", _) => Self(StatusCode::CONFLICT, "last_lead"),
                ("23503", None) => UNKNOWN_PERSON,
                ("23505", Some("cases_reference_key")) => {
                    Self(StatusCode::CONFLICT, "reference_taken")
                }
                ("P0002", _) => NOT_FOUND,
                _ => return None,
            })
        });
        match refusal {
            Some(refusal) => {
                tracing::warn!(%error, "change refused");
                refusal
            }
            None => Self(unavailable(error), "unavailable"),
        }
    }
}

impl From<vette_core::Error> for Refusal {
    fn from(error: vette_core::Error) -> Self {
        tracing::error!(%error, "custody record could not be built");
        Self(StatusCode::INTERNAL_SERVER_ERROR, "unavailable")
    }
}

async fn append(
    transaction: &mut Transaction<'static, Postgres>,
    previous: Option<&Head>,
    case_id: Uuid,
    session: &Session,
    action: Action,
) -> Result<Head, Refusal> {
    let record = Record::new(previous, case_id, &session.subject, action)?;
    sqlx::query(
        "insert into custody_events (case_id, seq, prev_hash, hash, body)
         values ($1, $2, decode($3, 'hex'), decode($4, 'hex'), $5)",
    )
    .bind(case_id)
    .bind(i64::try_from(record.head.seq).unwrap_or(i64::MAX))
    .bind(&record.prev_hash)
    .bind(&record.head.hash)
    .bind(&record.body)
    .execute(&mut **transaction)
    .await?;
    Ok(record.head)
}

/// The end of a case's chain, held until the transaction is over so that writers take
/// turns. A case the person has nothing to do with looks like one that does not exist.
async fn hold_head(
    transaction: &mut Transaction<'static, Postgres>,
    case_id: Uuid,
) -> Result<Head, Refusal> {
    sqlx::query("select pg_advisory_xact_lock(hashtextextended($1::text, 0))")
        .bind(case_id)
        .execute(&mut **transaction)
        .await?;
    let (seq, hash): (i64, String) =
        sqlx::query_as("select seq, encode(hash, 'hex') from custody_head($1)")
            .bind(case_id)
            .fetch_optional(&mut **transaction)
            .await?
            .ok_or(NOT_FOUND)?;
    Ok(Head { seq: seq.unsigned_abs(), hash })
}

#[derive(Deserialize)]
pub struct NewCase {
    reference: String,
    title: String,
    lead: String,
}

pub async fn open(
    session: Session,
    State(app): State<App>,
    Json(new): Json<NewCase>,
) -> Result<(StatusCode, Json<serde_json::Value>), Refusal> {
    let (reference, title) = (new.reference.trim(), new.title.trim());
    if [reference, title].iter().any(|text| text.is_empty() || text.chars().count() > LONGEST) {
        return Err(Refusal(StatusCode::UNPROCESSABLE_ENTITY, "bad_text"));
    }
    let mut transaction = session.begin(&app.pool).await?;
    let name = sqlx::query_scalar("select name from people where subject = $1")
        .bind(&new.lead)
        .fetch_optional(&mut *transaction)
        .await?
        .ok_or(UNKNOWN_PERSON)?;
    let id = Uuid::now_v7();
    let opened = Action::CaseOpened { reference: reference.into(), title: title.into() };
    let head = append(&mut transaction, None, id, &session, opened).await?;
    let lead = Action::MemberAdded { subject: new.lead, name, role: Role::Lead };
    append(&mut transaction, Some(&head), id, &session, lead).await?;
    transaction.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))))
}

#[derive(Deserialize)]
pub struct Membership {
    role: Role,
}

/// Adds someone, or changes the role they have.
pub async fn set_member(
    session: Session,
    State(app): State<App>,
    Path((case_id, subject)): Path<(Uuid, String)>,
    Json(Membership { role }): Json<Membership>,
) -> Result<StatusCode, Refusal> {
    let mut transaction = session.begin(&app.pool).await?;
    let mut head = hold_head(&mut transaction, case_id).await?;
    let (name, current): (String, Option<Column<Role>>) = sqlx::query_as(
        "select p.name, to_jsonb(m.role) from people p
         left join case_members m on m.subject = p.subject and m.case_id = $1
         where p.subject = $2",
    )
    .bind(case_id)
    .bind(&subject)
    .fetch_optional(&mut *transaction)
    .await?
    .ok_or(UNKNOWN_PERSON)?;
    if let Some(Column(current)) = current {
        if current == role {
            return Err(ALREADY_MEMBER);
        }
        let removed = Action::MemberRemoved { subject: subject.clone() };
        head = append(&mut transaction, Some(&head), case_id, &session, removed).await?;
    }
    let added = Action::MemberAdded { subject, name, role };
    append(&mut transaction, Some(&head), case_id, &session, added).await?;
    transaction.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn remove_member(
    session: Session,
    State(app): State<App>,
    Path((case_id, subject)): Path<(Uuid, String)>,
) -> Result<StatusCode, Refusal> {
    let mut transaction = session.begin(&app.pool).await?;
    let head = hold_head(&mut transaction, case_id).await?;
    let removed = Action::MemberRemoved { subject };
    append(&mut transaction, Some(&head), case_id, &session, removed).await?;
    transaction.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, Deserialize)]
pub struct Member {
    subject: String,
    name: String,
    role: Role,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Overview {
    id: String,
    reference: String,
    title: String,
    opened_at: String,
    #[sqlx(json)]
    members: Vec<Member>,
}

/// Every case, for administrators: who is on it, and nothing from inside it.
pub async fn overview(
    session: Session,
    State(app): State<App>,
) -> Result<Json<Vec<Overview>>, Refusal> {
    let mut transaction = session.begin(&app.pool).await?;
    if !is_administrator(&mut transaction).await? {
        return Err(Refusal(StatusCode::FORBIDDEN, "forbidden"));
    }
    let cases = sqlx::query_as(
        r#"select c.id::text, c.reference, c.title,
                  to_char(c.opened_at at time zone 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') as opened_at,
                  case_people(c.id) as members
           from cases c order by c.opened_at desc"#,
    )
    .fetch_all(&mut *transaction)
    .await?;
    Ok(Json(cases))
}

pub async fn is_administrator(
    transaction: &mut Transaction<'static, Postgres>,
) -> sqlx::Result<bool> {
    sqlx::query_scalar("select is_administrator()").fetch_one(&mut **transaction).await
}

#[derive(Deserialize)]
pub struct Search {
    #[serde(default)]
    q: String,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Person {
    subject: String,
    username: String,
    name: String,
}

/// People who can be put on a case. Only those who may do that get to search.
pub async fn people(
    session: Session,
    State(app): State<App>,
    Query(Search { q }): Query<Search>,
) -> Result<Json<Vec<Person>>, Refusal> {
    let mut transaction = session.begin(&app.pool).await?;
    let may: bool = sqlx::query_scalar(
        "select is_administrator() or exists (
             select from case_members where subject = current_subject() and role = 'lead')",
    )
    .fetch_one(&mut *transaction)
    .await?;
    if !may {
        return Err(Refusal(StatusCode::FORBIDDEN, "forbidden"));
    }
    let found = sqlx::query_as(
        "select subject, username, name from people
         where subject <> current_subject()
           and (position(lower($1) in lower(name)) > 0 or position(lower($1) in lower(username)) > 0)
         order by name, username limit 8",
    )
    .bind(q.trim())
    .fetch_all(&mut *transaction)
    .await?;
    Ok(Json(found))
}
