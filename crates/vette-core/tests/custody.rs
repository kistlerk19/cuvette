#![allow(clippy::unwrap_used)]

use std::{fs, path::Path};

use tempfile::TempDir;
use vette_core::{Action, Case, Error, Problem, Record, Role};

const ACTOR: &str = "examiner-1";

fn setup() -> (TempDir, Case, std::path::PathBuf) {
    let dir = TempDir::new().unwrap();
    let source = dir.path().join("disk.img");
    fs::write(&source, b"sector data").unwrap();
    let (case, _) = Case::create(&dir.path().join("case"), "2026-001", "Test", ACTOR).unwrap();
    (dir, case, source)
}

fn ledger(dir: &TempDir) -> std::path::PathBuf {
    dir.path().join("case/ledger.jsonl")
}

fn make_writable(path: &Path) {
    let mut permissions = fs::metadata(path).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    fs::set_permissions(path, permissions).unwrap();
}

fn object(dir: &TempDir, sha256: &str) -> std::path::PathBuf {
    dir.path().join("case/objects").join(&sha256[..2]).join(sha256)
}

#[test]
fn intact_case_verifies_against_an_earlier_checkpoint() {
    let (dir, case, source) = setup();
    let first = case.ingest(&source, None, ACTOR).unwrap();
    case.ingest(&source, Some(&first.digests.sha256), ACTOR).unwrap();
    let report =
        Case::open(&dir.path().join("case")).unwrap().verify(Some(&first.head.hash)).unwrap();
    assert_eq!(report.problems, []);
    assert_eq!(report.evidence_checked, 2);
    assert_eq!(fs::read(&source).unwrap(), b"sector data");
    assert!(fs::metadata(object(&dir, &first.digests.sha256)).unwrap().permissions().readonly());
}

#[test]
fn altered_missing_and_unrecorded_objects_are_reported() {
    let (dir, case, source) = setup();
    let altered = case.ingest(&source, None, ACTOR).unwrap();
    fs::write(&source, b"other").unwrap();
    let missing = case.ingest(&source, None, ACTOR).unwrap();

    let path = object(&dir, &altered.digests.sha256);
    make_writable(&path);
    fs::write(&path, b"sector dat4").unwrap();
    fs::remove_file(object(&dir, &missing.digests.sha256)).unwrap();
    let planted = dir.path().join("case/objects/planted");
    fs::write(&planted, b"x").unwrap();

    let problems = case.verify(None).unwrap().problems;
    assert_eq!(problems.len(), 3);
    assert!(
        matches!(&problems[0], Problem::Altered { evidence_id, .. } if *evidence_id == altered.id)
    );
    assert!(
        matches!(&problems[1], Problem::Missing { evidence_id, .. } if *evidence_id == missing.id)
    );
    assert_eq!(problems[2], Problem::Unrecorded(planted));
}

#[test]
fn wrong_acquisition_hash_is_refused_and_recorded() {
    let (_dir, case, source) = setup();
    let result = case.ingest(&source, Some(&"0".repeat(64)), ACTOR);
    assert!(matches!(result, Err(Error::AcquisitionMismatch { .. })));
    let history = case.history().unwrap();
    assert!(matches!(history[1].action, Action::EvidenceRejected { .. }));
    let report = case.verify(None).unwrap();
    assert_eq!((report.evidence_checked, report.problems.len()), (0, 0));
}

#[test]
fn edited_or_removed_entries_break_the_chain() {
    let (dir, case, source) = setup();
    case.ingest(&source, None, ACTOR).unwrap();
    case.ingest(&source, None, ACTOR).unwrap();
    let original = fs::read_to_string(ledger(&dir)).unwrap();

    fs::write(ledger(&dir), original.replacen(ACTOR, "examiner-2", 1)).unwrap();
    assert!(matches!(case.verify(None), Err(Error::Ledger { seq: 0, .. })));

    let without_second: String = original
        .lines()
        .enumerate()
        .filter(|(i, _)| *i != 1)
        .map(|(_, l)| format!("{l}\n"))
        .collect();
    fs::write(ledger(&dir), without_second).unwrap();
    assert!(matches!(case.verify(None), Err(Error::Ledger { seq: 1, .. })));
    assert!(case.ingest(&source, None, ACTOR).is_err(), "a broken ledger must not be extended");

    fs::write(ledger(&dir), original.trim_end()).unwrap();
    assert!(matches!(case.verify(None), Err(Error::Ledger { seq: 2, .. })));
}

#[test]
fn only_a_checkpoint_reveals_a_cut_tail() {
    let (dir, case, source) = setup();
    let before = fs::read_to_string(ledger(&dir)).unwrap();
    let head = case.ingest(&source, None, ACTOR).unwrap().head.hash;
    fs::write(ledger(&dir), before).unwrap();
    fs::remove_dir_all(dir.path().join("case/objects")).unwrap();
    fs::create_dir(dir.path().join("case/objects")).unwrap();

    assert_eq!(case.verify(None).unwrap().problems, []);
    assert_eq!(case.verify(Some(&head)).unwrap().problems, [Problem::CheckpointMissing(head)]);
}

#[test]
fn concurrent_intake_keeps_one_valid_chain() {
    let (_dir, case, source) = setup();
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| case.ingest(&source, None, ACTOR).unwrap());
        }
    });
    let report = case.verify(None).unwrap();
    assert_eq!((report.evidence_checked, report.head.seq), (8, 8));
    assert_eq!(report.problems, []);
}

#[test]
fn refuses_directories_blank_actors_and_occupied_case_paths() {
    let (dir, case, source) = setup();
    assert!(matches!(case.ingest(dir.path(), None, ACTOR), Err(Error::NotAFile(_))));
    assert!(matches!(case.ingest(&source, None, "  "), Err(Error::EmptyActor)));
    let occupied = Case::create(&dir.path().join("case"), "x", "x", ACTOR);
    assert!(matches!(occupied, Err(Error::CaseExists(_))));
}

/// tests/v1-ledger.jsonl was accepted by the verifier that knew only the first three
/// actions. It must verify forever: ledgers like it are evidence in closed cases.
#[test]
fn a_ledger_from_before_member_records_still_verifies() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("ledger.jsonl"), include_str!("v1-ledger.jsonl")).unwrap();
    let history = Case::open(dir.path()).unwrap().history().unwrap();
    assert_eq!(history.len(), 3);
    assert!(matches!(history[1].action, Action::EvidenceIngested { .. }));
}

#[test]
fn records_built_for_the_database_form_a_valid_ledger() {
    let dir = TempDir::new().unwrap();
    let id = "0197f000-0000-7000-8000-000000000001".parse().unwrap();
    let actions = [
        Action::CaseOpened { reference: "S-1".into(), title: "Sample".into() },
        Action::MemberAdded { subject: "u-1".into(), name: "Lee".into(), role: Role::Lead },
        Action::MemberRemoved { subject: "u-1".into() },
    ];
    let mut ledger = String::new();
    let mut head = None;
    for action in actions.clone() {
        let record = Record::new(head.as_ref(), id, ACTOR, action).unwrap();
        let (prev, hash, body) = (&record.prev_hash, &record.head.hash, &record.body);
        ledger += &format!("{{\"prev_hash\":\"{prev}\",\"hash\":\"{hash}\",\"body\":{body}}}\n");
        head = Some(record.head);
    }
    // The database reads these exact names.
    assert!(
        ledger.contains(r#"{"type":"member_added","subject":"u-1","name":"Lee","role":"lead"}"#)
    );
    assert!(ledger.contains(r#"{"type":"member_removed","subject":"u-1"}"#));

    fs::write(dir.path().join("ledger.jsonl"), ledger).unwrap();
    let history = Case::open(dir.path()).unwrap().history().unwrap();
    assert_eq!(history.into_iter().map(|event| event.action).collect::<Vec<_>>(), actions);
    assert!(matches!(Record::new(None, id, " ", actions[2].clone()), Err(Error::EmptyActor)));
}
