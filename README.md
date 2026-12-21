# Vette

Digital forensics platform for evidence intake, chain of custody and analysis,
built for agencies that may run it without internet access.

**Status: scaffold.** Intake, custody and verification work from the command
line. The API has no authentication and serves no case data. Do not use it on
real evidence yet; see the gaps in [docs/threat-model.md](docs/threat-model.md).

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

Needs Rust 1.94+, uv, pnpm, just, Postgres 18 binaries, and Docker for `dev-db`
and `analyze`.

```sh
just check    # all tests, linters and builds
just dev-db   # Postgres in Docker, with migrations applied
just api      # http://127.0.0.1:8080/readyz
just web      # http://127.0.0.1:5173
```

## Layout

| Path | Contents |
|---|---|
| `crates/vette-core` | Hashing, evidence store, custody ledger. No network or database |
| `crates/vette-cli` | The `vette` command |
| `crates/vette-api` | HTTP API and database migrations |
| `db` | Schema, access policies and their tests |
| `analyzers` | Sandboxed Python parsers and their contract |
| `web` | React interface |
| `deploy` | Local development services |
| `docs` | [Architecture and stack](docs/architecture.md), [threat model](docs/threat-model.md) |
