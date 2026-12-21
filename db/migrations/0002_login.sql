-- Both tables store only a hash of the browser's cookie, so reading them does
-- not let anyone take over a session.

-- A login that has been sent to the identity provider and not come back yet.
create table login_attempts (
    token_hash  bytea primary key check (octet_length(token_hash) = 32),
    state       text not null,
    nonce       text not null,
    verifier    text not null,
    created_at  timestamptz not null default now()
);

create table sessions (
    token_hash    bytea primary key check (octet_length(token_hash) = 32),
    -- Matches case_members.subject.
    subject       text not null check (subject <> ''),
    name          text not null,
    -- Given back at logout so the identity provider knows whose session to end.
    -- Vette never accepts it as proof of anything.
    id_token      text not null,
    created_at    timestamptz not null default now(),
    last_seen_at  timestamptz not null default now()
);

grant select, insert, delete on login_attempts, sessions to vette_app;
-- Not the subject or start time: a session cannot be handed over or extended.
grant update (last_seen_at) on sessions to vette_app;
