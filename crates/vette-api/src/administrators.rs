//! Appointing administrators from the server's command line. The API's database role
//! cannot do this, so taking over the API is not enough to create one.

use anyhow::{Result, bail};
use clap::Subcommand;
use sqlx::PgPool;

#[derive(Subcommand)]
pub enum Change {
    /// Let someone open cases and manage the members of any case
    Add {
        /// Username or subject of someone who has signed in to Vette before
        person: String,
    },
    /// Take that back. Their memberships stay as they are
    Remove { person: String },
    /// Show who the administrators are
    List,
}

pub async fn run(change: Change, pool: &PgPool) -> Result<()> {
    let (person, statement, done) = match &change {
        Change::List => {
            let all: Vec<(String, String, String)> = sqlx::query_as(
                "select name, username, subject from administrators join people using (subject)
                 order by name",
            )
            .fetch_all(pool)
            .await?;
            for (name, username, subject) in all {
                println!("{name}  {username}  {subject}");
            }
            return Ok(());
        }
        Change::Add { person } => (
            person,
            "insert into administrators (subject) values ($1) on conflict do nothing",
            "is an administrator",
        ),
        Change::Remove { person } => {
            (person, "delete from administrators where subject = $1", "is not an administrator")
        }
    };
    let found: Vec<(String, String)> =
        sqlx::query_as("select subject, name from people where username = $1 or subject = $1")
            .bind(person)
            .fetch_all(pool)
            .await?;
    let [(subject, name)] = found.as_slice() else {
        if found.is_empty() {
            bail!("nobody called {person:?} has signed in to Vette yet");
        }
        // Providers can hand a username on. The subject belongs to one person for good.
        for (subject, name) in &found {
            eprintln!("{name}  {subject}");
        }
        bail!("several people are called {person:?}; repeat with one of these subjects");
    };
    sqlx::query(statement).bind(subject).execute(pool).await?;
    println!("{name} ({subject}) {done}");
    Ok(())
}
