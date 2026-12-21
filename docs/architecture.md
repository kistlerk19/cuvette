# Architecture

## Stack

| Part | Choice | Why | Instead of |
|---|---|---|---|
| Evidence core, CLI, API | Rust, axum | Handles untrusted files without memory-safety bugs; ships as one binary to offline sites | Go: good, but weaker for later binary parsing. C++: memory safety. Laravel Rust: beta in December 2026, and its encryption is not FIPS validated; look again at 1.0 |
| Analyzers | Python in containers | The established forensic libraries (dfVFS, Plaso, Volatility 3) are Python | Rewriting parsers that examiners already trust |
| Metadata | PostgreSQL 18 | Row-level security, constraints and triggers enforce access and custody below the API | Document or graph stores: weaker guarantees. Add a graph index later if link analysis needs it |
| Evidence objects | Files named by SHA-256; later S3 Object Lock on Ceph RGW or an appliance | Verifiable without the application | MinIO: community repository archived in 2026 |
| Search | Postgres full text first, OpenSearch when volume demands it | One less system to accredit | OpenSearch from day one |
| Interface | TypeScript, Svelte, Vite | Static files, no server runtime, no external assets, few dependencies to review | React: sound, but larger. Electron: large patching burden |
| Identity | Keycloak or the agency's provider, over OIDC, with smart cards | Agencies bring their own identity | Built-in passwords |
| Cryptography | AWS-LC through `aws-lc-rs` | FIPS 140-3 validated module usable from Rust | RustCrypto, ring: not validated |

Object storage, OpenSearch and the forensic libraries are decisions, not code:
nothing in the repository uses them yet.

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

## Login

The API runs the OpenID Connect authorization code flow with PKCE and keeps every token
on the server. The browser gets one random cookie, and the database stores only its hash.
Sessions end after 15 minutes idle or 12 hours, the NIST SP 800-63B limits for the highest
assurance level. Signing out also ends the session at the identity provider.

- The provider's `sub` claim is the identity. It must match `case_members.subject`.
- Handlers read case data only through `Session::begin`, which tells row-level security
  who is asking. A query outside it returns nothing.
- The provider decides how people prove who they are. Require smart cards there.
- `jsonwebtoken` with AWS-LC checks tokens. The usual `openidconnect` crate relies on
  libraries that are not FIPS validated.
- The API has no TLS and accepts only local connections. Put a TLS proxy on the same
  machine, and serve `web/dist` and `/api` from one host name.

## Custody format

Each event stores `hash = SHA-256("vette.custody.v1\n" || previous hash || body)`.
The rule is implemented in `crates/vette-core/src/ledger.rs` and enforced again by
a constraint in `db/migrations/0001_init.sql`. `db/test.sh` checks that they agree.
Changing the format needs a new version string, never an edit to `v1`.

## FIPS

`cargo build -p vette-cli --locked --features vette-core/fips` links AWS-LC FIPS 4.x,
and `just check-fips` runs the tests against it. `bindgen` and `prettyplease`
must share one major version of `syn` or this build breaks. `Cargo.lock` holds both on
`syn` 2, but `cargo add` and `cargo update` can move either one, so run `check-fips`
after them. NIST lists that module as active under certificates 5595 (dynamic) and 5596
(static).

Before claiming compliance:

- Confirm that the exact module version in `Cargo.lock` is the one on the certificate.
- Build and run on an operating environment listed there. macOS is not.
- Enable the `fips` feature of rustls too, for the API's calls to the identity provider.

FIPS 140-2 certificates moved to the historical list on 21 September 2026, so do
not accept components that rely on them.

## Build order

1. Case administration: opening cases and managing members, with every change recorded.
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
