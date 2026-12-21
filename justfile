set shell := ["bash", "-euo", "pipefail", "-c"]

export VETTE_DB_PASSWORD_FILE := justfile_directory() / "deploy/secrets/postgres_password"

default:
    @just --list

# Everything that must pass before a change is merged
[parallel]
check: check-rust check-db check-analyzers check-web

check-rust:
    cargo fmt --check
    cargo clippy --workspace --all-targets --locked --quiet -- -D warnings
    cargo test --workspace --locked --quiet

# Slow the first time; needs CMake and Go. Run after any dependency change
check-fips:
    CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target}/fips" cargo test --workspace --locked --quiet --features vette-core/fips

# Uses a throwaway cluster; needs local Postgres binaries, not a running server
check-db:
    db/test.sh

check-analyzers:
    cd analyzers && uv run --locked ruff format --check . && uv run --locked ruff check . && uv run --locked pytest -q

check-web:
    cd web && pnpm install --frozen-lockfile && pnpm build

# Create the local database password if there is none
dev-secrets:
    mkdir -p -m 700 deploy/secrets
    test -s "$VETTE_DB_PASSWORD_FILE" || (umask 077 && openssl rand -hex 24 > "$VETTE_DB_PASSWORD_FILE")

# Start Postgres and apply migrations
dev-db: dev-secrets
    docker compose -f deploy/compose.yml up -d --wait
    cargo run --quiet -p vette-api -- migrate

api:
    cargo run -p vette-api -- serve

web:
    cd web && pnpm install --frozen-lockfile && pnpm dev

# Run an analyzer on one stored object, without network or write access
analyze object:
    docker build --quiet -t vette-analyzer-fileinfo analyzers
    docker run --rm --network none --read-only --cap-drop ALL \
        --security-opt no-new-privileges --pids-limit 64 --memory 1g \
        --mount type=bind,src="$(realpath '{{ object }}')",dst=/evidence,readonly \
        vette-analyzer-fileinfo /evidence
