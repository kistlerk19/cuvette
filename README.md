# Vette

Digital forensics platform for evidence intake, chain of custody and analysis,
built for agencies that may run it without internet access.

**Status: scaffold.** Intake, custody and verification work from the command
line. In the browser, people sign in through their agency's identity provider,
open cases and decide who is on them. Do not use it on real evidence yet; see the gaps in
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

Sign in as `examiner` or `administrator`. Both use the password in
`deploy/secrets/dev_user_password`. Use Chrome or Firefox: Safari rejects the secure login
cookies on plain `localhost`.

### Appoint an administrator

Administrators open cases and can change who is on any of them. They are appointed on the
server with the database password, after they have signed in once:

```sh
just administrator add <username>
just administrator remove <username>
just administrator list
```

Nobody can add themselves to a case, so opening one takes two people: an administrator,
and a lead who has also signed in once. Locally, sign in as each account, then run
`just administrator add administrator`.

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
| `docs` | [Architecture and stack](docs/architecture.md), [case administration](docs/case-administration.md), [roadmap](docs/roadmap.md), [threat model](docs/threat-model.md) |
