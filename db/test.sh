#!/usr/bin/env bash
# Runs the migrations, policy tests and login tests on a throwaway Postgres cluster.
# Never touches an existing server. Arguments go to cargo, e.g. --features.
set -euo pipefail
cd "$(dirname "$0")/.."

bin=$(pg_config --bindir)
work=$(mktemp -d)
api_pid=
cleanup() {
    [[ -n $api_pid ]] && kill "$api_pid" 2>/dev/null || true
    "$bin/pg_ctl" -D "$work/data" -m immediate stop >/dev/null 2>&1 || true
    rm -rf "$work"
}
trap cleanup EXIT

cargo build --quiet --workspace "$@"
target=${CARGO_TARGET_DIR:-target}/debug
# On macOS the FIPS module is a separate library that only cargo knows how to find.
fips=$(find "$target/build" -name 'libaws_lc_fips*_crypto.dylib' -print -quit)
if [ -n "$fips" ]; then
    export DYLD_FALLBACK_LIBRARY_PATH="$PWD/$(dirname "$fips")"
fi

port=$((20000 + RANDOM % 20000))
(umask 077 && openssl rand -hex 24 > "$work/password")
"$bin/initdb" -D "$work/data" -U vette --auth=scram-sha-256 --pwfile="$work/password" \
    --no-sync -E UTF8 --locale=C >/dev/null
"$bin/pg_ctl" -D "$work/data" -w -l "$work/log" \
    -o "-c listen_addresses=127.0.0.1 -p $port -k '' -c fsync=off" start >/dev/null

(umask 077 && echo "127.0.0.1:$port:*:vette:$(cat "$work/password")" > "$work/pgpass")
export PGPASSFILE=$work/pgpass PGHOST=127.0.0.1 PGPORT=$port PGUSER=vette PGDATABASE=postgres
export VETTE_DB_PORT=$port VETTE_DB_NAME=postgres VETTE_DB_PASSWORD_FILE=$work/password

"$target/vette-api" migrate
"$target/vette-api" migrate # must be repeatable

echo 'sample "evidence" \ bytes' > "$work/sample"
"$target/vette" init "$work/case" --reference T-1 --title 'Ünïcode "quoted" \ title' --actor alice >/dev/null
"$target/vette" ingest "$work/case" "$work/sample" --actor alice >/dev/null
"$target/vette" ingest "$work/case" "$work/sample" --actor alice >/dev/null

psql -qX -v ON_ERROR_STOP=1 -c 'create table ledger_lines (line text)'
psql -qX -v ON_ERROR_STOP=1 \
    -c "\\copy ledger_lines from '$work/case/ledger.jsonl' with (format csv, delimiter E'\\x01', quote E'\\x02')"
psql -qX -o /dev/null -f db/tests/policies.sql

cargo test --quiet --workspace "$@" -- --ignored

api_port=$((port + 1))
export VETTE_PUBLIC_URL=http://localhost VETTE_OIDC_ISSUER=http://localhost:1
export VETTE_OIDC_CLIENT_SECRET_FILE=$work/password
"$target/vette-api" serve --listen "127.0.0.1:$api_port" >"$work/api.log" 2>&1 &
api_pid=$!
curl -fsS --retry 20 --retry-delay 1 --retry-connrefused "http://127.0.0.1:$api_port/readyz" >/dev/null \
    || { cat "$work/api.log"; exit 1; }
echo "database: ok"
