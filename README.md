# Vette

Digital forensics platform for evidence intake, chain of custody and analysis,
built for agencies that may run it without internet access.

**Status: scaffold.** Intake, custody and verification work from the command
line. In the browser, people sign in through their agency's identity provider and
see their own cases, read-only. Do not use it on real evidence yet; see the gaps in
[docs/threat-model.md](docs/threat-model.md).

## Try it

```sh
cargo build
target/debug/vette init   /path/to/case --reference 2026-001 --title "Example" --actor you
target/debug/vette ingest /path/to/case disk.img --actor you --sha256 <hash from acquisition>
target/debug/vette verify /path/to/case --checkpoint <head hash you wrote down earlier>
target/debug/vette log    /path/to/case
```

Each command that changes a case prints a new `head` hash. Record it somewhere
this machine cannot reach. It is what proves later that history was not rewritten.

## Develop

Needs Rust 1.94+, uv, pnpm, just, Postgres 18 binaries, and Docker for `dev-up`
and `analyze`.

```sh
just check    # all tests, linters and builds
just dev-up   # Postgres and Keycloak in Docker, with migrations applied
just api
just web      # http://localhost:5180
```

Sign in as `examiner`. The password is in `deploy/secrets/dev_user_password`. That
account's subject, which `case_members` needs, is fixed in
`deploy/keycloak/vette-realm.json`. Use Chrome or Firefox: Safari rejects the secure
login cookies on plain `localhost`.

## Layout

| Path | Contents |
|---|---|
| `crates/vette-core` | Hashing, evidence store, custody ledger. No network or database |
| `crates/vette-cli` | The `vette` command |
| `crates/vette-api` | HTTP API, login and database migrations |
| `db` | Schema, access policies and their tests |
| `analyzers` | Sandboxed Python parsers and their contract |
| `web` | Svelte interface |
| `deploy` | Local development services, and the Keycloak theme that matches the interface |
| `docs` | [Architecture and stack](docs/architecture.md), [roadmap](docs/roadmap.md), [threat model](docs/threat-model.md) |
