# Threat model

The outcome to prevent: evidence that is altered, exposed or inadmissible, or a
custody record that cannot be defended in court.

| Threat | In place | Missing |
|---|---|---|
| Evidence altered after intake | SHA-256 and SHA-512 at intake, read-only objects, `verify` re-hashes everything | Write-once storage: the file owner can still replace objects. With Ceph, Object Lock does not bind cluster administrators, so restrict that access separately |
| Wrong or damaged copy taken in | `--sha256` refuses a mismatch and records the attempt | Reading E01 and AFF4 internal hashes |
| Ledger entry edited or removed | Hash chain; a broken ledger cannot be extended | |
| Whole ledger rewritten, or its end cut off | Detected only with a `--checkpoint` recorded elsewhere | Signed, automatic external checkpoints |
| False identity in the ledger | None: the CLI records `--actor` as typed | Intake through the API under the signed-in identity; signed events |
| Forged, stolen or replayed login | Signature, issuer, audience, nonce and expiry checks; PKCE; single-use attempts tied to one browser; attacks covered by tests | Vette does not check that a smart card was used; login rate limits |
| Session theft | Cookie hidden from scripts and other sites; only hashes stored; 15 minutes idle, 12 hours at most | Content security policy, set by the TLS proxy |
| Unattended workstation | Case data leaves the screen after 15 minutes; signing out also ends the provider's session | |
| Account disabled while signed in | Session ends within 12 hours | Back-channel logout from the provider |
| Examiner opens another team's case | Row-level security driven by the signed-in identity, closed by default, tested | |
| API compromised | Database role cannot edit history or grant access | It can still act as any member of any case |
| Database administrator abuses access | Triggers stop accidents only | External checkpoints; separate duties |
| Malicious evidence exploits a parser | Container without network, privileges or write access | gVisor or a microVM for highly sensitive use |
| Evidence read from disk or backup | None | Encryption at rest with keys in an HSM |
| Views and exports leave no trace | Sign-ins and refusals go to the API log; views do not | Read auditing in the database |
| Compromised dependency | Lock files, container images pinned by digest | SBOM, `cargo-deny`, vendoring, signed builds |

The original device is outside this system. Use a hardware write blocker and record
the acquisition hash before running `vette ingest`.
