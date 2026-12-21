//! Append-only custody ledger, one JSON object per line.
//!
//! Each entry's hash is SHA-256(DOMAIN || previous hash || body bytes). The body
//! is hashed exactly as stored, never re-serialized, so verification does not
//! depend on the JSON library. db/migrations enforces the same formula.
//!
//! The chain exposes edits, reordering and removal of earlier entries. It cannot
//! expose a full rewrite or a cut tail by someone who controls the file: that
//! needs a head hash recorded elsewhere (see `Case::verify`).

use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::Path,
};

use aws_lc_rs::digest::{Context, SHA256};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use uuid::Uuid;

use crate::{Digests, Error, IoContext, Result};

const DOMAIN: &[u8] = b"vette.custody.v1\n";
const GENESIS: [u8; 32] = [0; 32];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    CaseOpened {
        reference: String,
        title: String,
    },
    EvidenceIngested {
        evidence_id: Uuid,
        source_path: String,
        digests: Digests,
        /// True when the digest was checked against one recorded at acquisition.
        acquisition_hash_checked: bool,
    },
    EvidenceRejected {
        source_path: String,
        expected_sha256: String,
        actual_sha256: String,
    },
    MemberAdded {
        /// The identity provider's name for the person, which never changes.
        subject: String,
        /// What they were called that day, for people reading the record later.
        name: String,
        role: Role,
    },
    MemberRemoved {
        subject: String,
    },
}

/// Matches the check on `case_members.role`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Lead,
    Analyst,
    Reviewer,
    Auditor,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub seq: u64,
    pub case_id: Uuid,
    pub at: Timestamp,
    pub actor: String,
    pub action: Action,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    prev_hash: String,
    hash: String,
    body: Box<RawValue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Head {
    pub seq: u64,
    pub hash: String,
}

/// A new record, ready to be stored in a ledger file or in `custody_events`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub head: Head,
    pub prev_hash: String,
    pub body: String,
}

impl Record {
    /// Extends the chain that ends in `previous`, or starts one.
    pub fn new(
        previous: Option<&Head>,
        case_id: Uuid,
        actor: &str,
        action: Action,
    ) -> Result<Self> {
        if actor.trim().is_empty() {
            return Err(Error::EmptyActor);
        }
        let seq = previous.map_or(0, |head| head.seq + 1);
        let fail = |reason: String| Error::Ledger { seq, reason };
        let prev_hash =
            previous.map_or_else(|| hex::encode(GENESIS), |previous| previous.hash.clone());
        let event =
            Event { seq, case_id, at: Timestamp::now(), actor: actor.trim().into(), action };
        let body = serde_json::to_string(&event).map_err(|e| fail(e.to_string()))?;
        let prev = hex::decode(&prev_hash).map_err(|e| fail(e.to_string()))?;
        let hash = hex::encode(link(&prev, &body));
        Ok(Self { head: Head { seq, hash }, prev_hash, body })
    }
}

pub(crate) struct Chain {
    pub events: Vec<Event>,
    pub hashes: Vec<String>,
}

impl Chain {
    pub fn head(&self) -> Option<Head> {
        let hash = self.hashes.last()?.clone();
        Some(Head { seq: self.hashes.len() as u64 - 1, hash })
    }
}

fn link(prev: &[u8], body: &str) -> [u8; 32] {
    let mut context = Context::new(&SHA256);
    context.update(DOMAIN);
    context.update(prev);
    context.update(body.as_bytes());
    let mut out = [0; 32];
    out.copy_from_slice(context.finish().as_ref());
    out
}

fn parse(text: &str) -> Result<Chain> {
    let mut chain = Chain { events: Vec::new(), hashes: Vec::new() };
    let mut prev = GENESIS;
    if !text.is_empty() && !text.ends_with('\n') {
        let seq = text.lines().count() as u64 - 1;
        return Err(Error::Ledger { seq, reason: "last line is incomplete".into() });
    }
    for (index, line) in text.lines().enumerate() {
        let seq = index as u64;
        let fail = |reason: String| Error::Ledger { seq, reason };
        let entry: Entry = serde_json::from_str(line).map_err(|e| fail(e.to_string()))?;
        if entry.prev_hash != hex::encode(prev) {
            return Err(fail("does not link to the entry before it".into()));
        }
        prev = link(&prev, entry.body.get());
        if entry.hash != hex::encode(prev) {
            return Err(fail("contents do not match the recorded hash".into()));
        }
        let event: Event =
            serde_json::from_str(entry.body.get()).map_err(|e| fail(e.to_string()))?;
        if event.seq != seq {
            return Err(fail(format!("claims sequence number {}", event.seq)));
        }
        if chain.events.first().is_some_and(|first| first.case_id != event.case_id) {
            return Err(fail("belongs to a different case".into()));
        }
        chain.events.push(event);
        chain.hashes.push(entry.hash);
    }
    Ok(chain)
}

pub(crate) fn read(path: &Path) -> Result<Chain> {
    let mut file = File::open(path).at(path)?;
    file.lock_shared().at(path)?;
    let mut text = String::new();
    file.read_to_string(&mut text).at(path)?;
    parse(&text)
}

/// Verifies the whole chain before extending it: a damaged ledger must not
/// gain new entries that make it look healthy.
pub(crate) fn append(path: &Path, case_id: Uuid, actor: &str, action: Action) -> Result<Head> {
    let mut file = OpenOptions::new().read(true).append(true).open(path).at(path)?;
    file.lock().at(path)?;
    let mut text = String::new();
    file.read_to_string(&mut text).at(path)?;
    let chain = parse(&text)?;

    let seq = chain.events.len() as u64;
    let fail = |reason: String| Error::Ledger { seq, reason };
    if chain.events.first().is_some_and(|first| first.case_id != case_id) {
        return Err(fail("belongs to a different case".into()));
    }
    let Record { head, prev_hash, body } =
        Record::new(chain.head().as_ref(), case_id, actor, action)?;
    let body = RawValue::from_string(body).map_err(|e| fail(e.to_string()))?;
    let entry = Entry { prev_hash, hash: head.hash.clone(), body };

    let mut line = serde_json::to_string(&entry).map_err(|e| fail(e.to_string()))?;
    line.push('\n');
    file.write_all(line.as_bytes()).at(path)?;
    file.sync_all().at(path)?;
    Ok(head)
}
