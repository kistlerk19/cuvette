-- Roles are cluster-wide, so the role may already exist from another database.
do $$
begin
    if not exists (select from pg_roles where rolname = 'vette_app') then
        create role vette_app nologin;
    end if;
end
$$;

create table cases (
    id         uuid primary key,
    reference  text not null unique,
    title      text not null,
    opened_at  timestamptz not null default now()
);

create table case_members (
    case_id  uuid not null references cases,
    subject  text not null check (subject <> ''),
    role     text not null check (role in ('lead', 'analyst', 'reviewer', 'auditor')),
    primary key (case_id, subject)
);
create index on case_members (subject);

create table evidence (
    id           uuid primary key,
    case_id      uuid not null references cases,
    sha256       bytea not null check (octet_length(sha256) = 32),
    sha512       bytea not null check (octet_length(sha512) = 64),
    size_bytes   bigint not null check (size_bytes >= 0),
    source_path  text not null
);
create index on evidence (case_id);
create index on evidence (sha256);

-- Same format as crates/vette-core/src/ledger.rs. body is text, not jsonb,
-- because jsonb would discard the exact bytes the hash covers.
create table custody_events (
    case_id      uuid not null references cases,
    seq          bigint not null check (seq >= 0),
    prev_hash    bytea not null check (octet_length(prev_hash) = 32),
    hash         bytea not null,
    body         text not null,
    recorded_at  timestamptz not null default now(),
    primary key (case_id, seq),
    constraint custody_hash_valid check (
        hash = sha256(convert_to(E'vette.custody.v1\n', 'UTF8') || prev_hash || convert_to(body, 'UTF8'))
    ),
    constraint custody_body_matches_row check (
        (body::jsonb ->> 'seq')::bigint is not distinct from seq
        and (body::jsonb ->> 'case_id')::uuid is not distinct from case_id
    )
);

create function check_custody_link() returns trigger language plpgsql as $$
declare
    last custody_events%rowtype;
begin
    select * into last from custody_events
        where case_id = new.case_id order by seq desc limit 1;
    if new.seq <> coalesce(last.seq + 1, 0)
        or new.prev_hash <> coalesce(last.hash, decode(repeat('00', 32), 'hex'))
    then
        raise exception 'custody event % does not extend the chain', new.seq
            using errcode = 'integrity_constraint_violation';
    end if;
    return new;
end
$$;
-- Two writers racing for one seq are settled by the primary key.
create trigger custody_link before insert on custody_events
    for each row execute function check_custody_link();

create function refuse_change() returns trigger language plpgsql as $$
begin
    raise exception '% on % is not allowed: table is append-only', tg_op, tg_table_name
        using errcode = 'insufficient_privilege';
end
$$;
create trigger append_only before update or delete or truncate on custody_events
    for each statement execute function refuse_change();
create trigger append_only before update or delete or truncate on evidence
    for each statement execute function refuse_change();

-- The API sets vette.subject per transaction from the authenticated identity.
-- Unset means no rows, so a forgotten setting fails closed.
create function current_subject() returns text language sql stable
    return nullif(current_setting('vette.subject', true), '');

alter table cases enable row level security;
alter table case_members enable row level security;
alter table evidence enable row level security;
alter table custody_events enable row level security;

create policy own_memberships on case_members for select to vette_app
    using (subject = current_subject());

create policy member_reads on cases for select to vette_app
    using (id in (select case_id from case_members where subject = current_subject()));

create policy member_reads on evidence for select to vette_app
    using (case_id in (select case_id from case_members where subject = current_subject()));
create policy examiner_adds on evidence for insert to vette_app
    with check (case_id in (
        select case_id from case_members
        where subject = current_subject() and role in ('lead', 'analyst')));

create policy member_reads on custody_events for select to vette_app
    using (case_id in (select case_id from case_members where subject = current_subject()));
create policy member_records on custody_events for insert to vette_app
    with check (case_id in (select case_id from case_members where subject = current_subject()));

-- No grant to create cases or change membership: that belongs to a separate
-- administrative path, so a compromised API cannot give itself access.
grant select on cases, case_members to vette_app;
grant select, insert on evidence, custody_events to vette_app;
