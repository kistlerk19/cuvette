use std::{
    collections::BTreeSet,
    fs::{self, File},
    path::{Path, PathBuf},
};

use uuid::Uuid;

use crate::{
    Action, Digests, Error, Event, Head, IoContext, Result,
    hash::{copy_and_hash, hash_reader, normalize_sha256},
    ledger,
};

/// A case directory: `ledger.jsonl` plus `objects/`, where every file is named
/// by its SHA-256. Case metadata is read from the ledger's first entry, so there
/// is no second copy outside the hash chain that could disagree with it.
pub struct Case {
    root: PathBuf,
    pub id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evidence {
    pub id: Uuid,
    pub digests: Digests,
    pub head: Head,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Problem {
    #[error("evidence {evidence_id}: object {sha256} is missing")]
    Missing { evidence_id: Uuid, sha256: String },
    #[error("evidence {evidence_id}: object {sha256} now hashes to {actual}")]
    Altered { evidence_id: Uuid, sha256: String, actual: String },
    #[error("{0} is in the evidence store but not in the ledger")]
    Unrecorded(PathBuf),
    #[error("checkpoint {0} is not in the ledger: history was rewritten or removed")]
    CheckpointMissing(String),
}

#[derive(Debug)]
pub struct VerifyReport {
    pub head: Head,
    pub evidence_checked: usize,
    pub problems: Vec<Problem>,
}

impl Case {
    pub fn create(root: &Path, reference: &str, title: &str, actor: &str) -> Result<(Self, Head)> {
        if actor.trim().is_empty() {
            return Err(Error::EmptyActor);
        }
        fs::create_dir_all(root).at(root)?;
        if fs::read_dir(root).at(root)?.next().is_some() {
            return Err(Error::CaseExists(root.into()));
        }
        let case = Self { root: root.into(), id: Uuid::now_v7() };
        fs::create_dir(case.objects()).at(case.objects())?;
        File::create_new(case.ledger()).at(case.ledger())?;
        let action = Action::CaseOpened { reference: reference.into(), title: title.into() };
        let head = ledger::append(&case.ledger(), case.id, actor, action)?;
        sync_dir(root)?;
        Ok((case, head))
    }

    pub fn open(root: &Path) -> Result<Self> {
        let path = root.join("ledger.jsonl");
        match ledger::read(&path)?.events.first() {
            Some(Event { case_id, action: Action::CaseOpened { .. }, .. }) => {
                Ok(Self { root: root.into(), id: *case_id })
            }
            _ => Err(Error::Ledger { seq: 0, reason: "does not open a case".into() }),
        }
    }

    pub fn history(&self) -> Result<Vec<Event>> {
        Ok(ledger::read(&self.ledger())?.events)
    }

    /// Copies `source` into the store and records it. The source is only ever
    /// opened for reading; write-blocking the original device is still the
    /// operator's job, because opening a file can update its access time.
    pub fn ingest(
        &self,
        source: &Path,
        expected_sha256: Option<&str>,
        actor: &str,
    ) -> Result<Evidence> {
        if actor.trim().is_empty() {
            return Err(Error::EmptyActor);
        }
        let expected = expected_sha256.map(normalize_sha256).transpose()?;
        let source = source.canonicalize().at(source)?;
        // Checked before opening: opening a FIFO would block forever.
        if !fs::metadata(&source).at(&source)?.is_file() {
            return Err(Error::NotAFile(source));
        }
        let input = File::open(&source).at(&source)?;
        let source_path = source.to_string_lossy().into_owned();

        let objects = self.objects();
        let mut temp =
            tempfile::Builder::new().prefix(".incoming-").tempfile_in(&objects).at(&objects)?;
        let digests = copy_and_hash(input, &mut temp).at(&source)?;

        if let Some(expected) = &expected
            && *expected != digests.sha256
        {
            let actual = digests.sha256;
            let action = Action::EvidenceRejected {
                source_path,
                expected_sha256: expected.clone(),
                actual_sha256: actual.clone(),
            };
            ledger::append(&self.ledger(), self.id, actor, action)?;
            return Err(Error::AcquisitionMismatch { expected: expected.clone(), actual });
        }

        self.store(temp, &digests.sha256)?;
        let id = Uuid::now_v7();
        let action = Action::EvidenceIngested {
            evidence_id: id,
            source_path,
            digests: digests.clone(),
            acquisition_hash_checked: expected.is_some(),
        };
        let head = ledger::append(&self.ledger(), self.id, actor, action)?;
        Ok(Evidence { id, digests, head })
    }

    /// Checks the chain and re-hashes every object. `checkpoint` is a head hash
    /// recorded outside this machine; without one, a complete rewrite of the
    /// ledger cannot be detected.
    pub fn verify(&self, checkpoint: Option<&str>) -> Result<VerifyReport> {
        let checkpoint = checkpoint.map(normalize_sha256).transpose()?;
        let chain = ledger::read(&self.ledger())?;
        let head = chain
            .head()
            .ok_or_else(|| Error::Ledger { seq: 0, reason: "ledger is empty".into() })?;
        let mut problems = Vec::new();
        if let Some(checkpoint) = checkpoint
            && !chain.hashes.contains(&checkpoint)
        {
            problems.push(Problem::CheckpointMissing(checkpoint));
        }

        let mut recorded = BTreeSet::new();
        let mut evidence_checked = 0;
        for event in &chain.events {
            let Action::EvidenceIngested { evidence_id, digests, .. } = &event.action else {
                continue;
            };
            evidence_checked += 1;
            let path = self.object(&digests.sha256);
            let sha256 = digests.sha256.clone();
            if !path.is_file() {
                problems.push(Problem::Missing { evidence_id: *evidence_id, sha256 });
            } else {
                let found = hash_reader(File::open(&path).at(&path)?).at(&path)?;
                if found != *digests {
                    let actual = found.sha256;
                    problems.push(Problem::Altered { evidence_id: *evidence_id, sha256, actual });
                }
            }
            recorded.insert(path);
        }
        for path in files_under(&self.objects())? {
            if !recorded.contains(&path) {
                problems.push(Problem::Unrecorded(path));
            }
        }
        Ok(VerifyReport { head, evidence_checked, problems })
    }

    fn store(&self, temp: tempfile::NamedTempFile, sha256: &str) -> Result<()> {
        let path = self.object(sha256);
        let dir = self.objects().join(&sha256[..2]);
        fs::create_dir_all(&dir).at(&dir)?;
        let mut permissions = temp.as_file().metadata().at(&path)?.permissions();
        permissions.set_readonly(true);
        temp.as_file().set_permissions(permissions).at(&path)?;
        temp.as_file().sync_all().at(&path)?;
        match temp.persist_noclobber(&path) {
            Ok(_) => {}
            // Same content ingested before: keep the stored copy if it is still good.
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
                let stored = hash_reader(File::open(&path).at(&path)?).at(&path)?;
                if stored.sha256 != sha256 {
                    return Err(Error::DamagedObject(sha256.into()));
                }
            }
            Err(e) => return Err(e.error).at(&path),
        }
        sync_dir(&dir)?;
        sync_dir(&self.objects())
    }

    fn ledger(&self) -> PathBuf {
        self.root.join("ledger.jsonl")
    }

    fn objects(&self) -> PathBuf {
        self.root.join("objects")
    }

    fn object(&self, sha256: &str) -> PathBuf {
        self.objects().join(&sha256[..2]).join(sha256)
    }
}

/// Makes a rename durable; without it a power cut can lose the directory entry.
fn sync_dir(path: &Path) -> Result<()> {
    if cfg!(unix) {
        File::open(path).and_then(|dir| dir.sync_all()).at(path)?;
    }
    Ok(())
}

fn files_under(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).at(dir)? {
        let entry = entry.at(dir)?;
        if entry.file_type().at(entry.path())?.is_dir() {
            files.extend(files_under(&entry.path())?);
        } else {
            files.push(entry.path());
        }
    }
    files.sort();
    Ok(files)
}
