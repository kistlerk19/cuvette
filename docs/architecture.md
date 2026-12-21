# Architecture

## Stack

| Part | Choice | Why | Instead of |
|---|---|---|---|
| Evidence core, CLI, API | Rust, axum | Handles untrusted files without memory-safety bugs; ships as one binary to offline sites | Go: good, but weaker for later binary parsing. C++: memory safety |
| Analyzers | Python in containers | The established forensic libraries (dfVFS, Plaso, Volatility 3) are Python | Rewriting parsers that examiners already trust |
| Metadata | PostgreSQL 18 | Row-level security, constraints and triggers enforce access and custody below the API | Document or graph stores: weaker guarantees. Add a graph index later if link analysis needs it |
| Evidence objects | Files named by SHA-256; later S3 Object Lock on Ceph RGW or an appliance | Verifiable without the application | MinIO: community repository archived in 2026 |
| Search | Postgres full text first, OpenSearch when volume demands it | One less system to accredit | OpenSearch from day one |
| Interface | TypeScript, React, Vite | Static files, no server runtime, no external assets | Electron: large patching burden |
| Identity | Keycloak or the agency's provider, over OIDC, with smart cards | Agencies bring their own identity | Built-in passwords |
| Cryptography | AWS-LC through `aws-lc-rs` | FIPS 140-3 validated module usable from Rust | RustCrypto, ring: not validated |

Identity, object storage, OpenSearch and the forensic libraries are decisions,
not code: nothing in the repository uses them yet.

## Boundaries

```
examiner -> web -> API -> Postgres        metadata, custody events, access rules
                    |
                    +--> vette-core -> evidence store    write once
                              |
                              +--> analyzer container    no network, read-only
```

- `vette-core` alone decides whether evidence is intact. It has no network code.
- Analyzers are treated as compromised by default, because evidence can contain
  exploits for the parser. They get one read-only object and return JSON.
- The API works as the `vette_app` database role, which cannot edit custody
  events, create cases or change who belongs to one.

## Custody format

Each event stores `hash = SHA-256("vette.custody.v1\n" || previous hash || body)`.
The rule is implemented in `crates/vette-core/src/ledger.rs` and enforced again by
a constraint in `db/migrations/0001_init.sql`. `db/test.sh` checks that they agree.
Changing the format needs a new version string, never an edit to `v1`.

## FIPS

`cargo build -p vette-cli --locked --features vette-core/fips` links AWS-LC FIPS 4.x,
and `just check-fips` runs the tests against it. `Cargo.lock` holds `prettyplease` at
0.2.37 because 0.3.0 breaks this build; run `check-fips` after `cargo update`. NIST
lists that module as active under certificates 5595 (dynamic) and 5596 (static).

Before claiming compliance:

- Confirm that the exact module version in `Cargo.lock` is the one on the certificate.
- Build and run on an operating environment listed there. macOS is not.
- Enable the `fips` feature of rustls for the API as well.

FIPS 140-2 certificates moved to the historical list on 21 September 2026, so do
not accept components that rely on them.

## Build order

1. Authentication and case administration. Nothing else in the API is safe before it.
2. Signed ledger checkpoints, with keys in an HSM and copies on a separate system.
3. Intake through the API, using the same `vette-core` path as the CLI.
4. An analyzer runner that checks `input_sha256` and records each run as a custody event.
5. dfVFS for disk images, then Plaso timelines, then Volatility 3 for memory.
6. Reports, and export in the CASE/UCO format for exchange with other tools.
7. Offline release: signed artifacts, SBOM, vendored dependencies.

## Open decisions

- **Jurisdiction and classification.** Decides accreditation (for example FedRAMP,
  CJIS or a national scheme), hosting and retention rules.
- **Scope.** This assumes evidence that has already been acquired. Live collection from
  endpoints would be a separate product with its own legal and security review.
- **Licences.** Volatility 3 has its own licence. Get legal review before
  redistributing it or any other analyzer dependency.
