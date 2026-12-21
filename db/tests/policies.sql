-- Run by db/test.sh after a ledger written by the vette CLI is loaded into the
-- staging table ledger_lines(line text).
\set ON_ERROR_STOP on

create function pg_temp.must_fail(statement text, expected text) returns void language plpgsql as $$
begin
    begin
        execute statement;
        set constraints all immediate;
    exception when others then
        if sqlerrm not like '%' || expected || '%' then
            raise exception 'wrong failure for [%]: %', statement, sqlerrm;
        end if;
        return;
    end;
    raise exception 'should have been refused: %', statement;
end
$$;

create temp table ledger as
select row_number() over () - 1 as seq,
       (line::json -> 'body' ->> 'case_id')::uuid as case_id,
       decode(line::json ->> 'prev_hash', 'hex') as prev_hash,
       decode(line::json ->> 'hash', 'hex') as hash,
       (line::json -> 'body')::text as body
from ledger_lines;
grant select on ledger to vette_app;

insert into cases (id, reference, title) values (gen_random_uuid(), 'T-2', 'not mine');
insert into people (subject, username, name)
    select s, s, initcap(s) from unnest(array['ada', 'alice', 'lee', 'lou', 'rita']) s;
insert into administrators (subject) values ('ada');

-- The CLI's ledger opens the case like any other record. Its members are added by hand,
-- because the CLI knows none.
begin;
set local role vette_app;
set local vette.subject = 'ada';
insert into custody_events (case_id, seq, prev_hash, hash, body)
    select case_id, seq, prev_hash, hash, body from ledger where seq = 0;
reset role;
insert into case_members select id, m.subject, m.role from cases,
    (values ('lee', 'lead'), ('alice', 'analyst'), ('rita', 'reviewer')) m (subject, role)
    where reference = 'T-1';
commit;

set role vette_app;

do $$ begin
    assert (select count(*) from cases) = 0, 'no subject must mean no rows';
end $$;

set vette.subject = 'alice';
do $$ begin
    assert (select array_agg(reference) from cases) = array['T-1'], 'only own cases are visible';
end $$;

-- Hashes computed in Rust must satisfy the database constraint.
insert into custody_events (case_id, seq, prev_hash, hash, body)
    select case_id, seq, prev_hash, hash, body from ledger where seq > 0 order by seq;
do $$ begin
    assert (select count(*) from custody_events) = (select count(*) from ledger), 'ledger loads';
    assert (select count(*) from ledger) >= 3, 'fixture has entries';
end $$;

select pg_temp.must_fail('update custody_events set body = body', 'permission denied');
select pg_temp.must_fail('delete from custody_events', 'permission denied');
select pg_temp.must_fail('insert into cases values (gen_random_uuid(), ''x'', ''x'')', 'permission denied');
select pg_temp.must_fail(
    'insert into case_members select id, ''mallory'', ''lead'' from cases', 'permission denied');
select pg_temp.must_fail(
    'insert into custody_events select case_id, seq + 9, prev_hash, hash, body from ledger where seq = 1',
    'does not extend the chain');

set vette.subject = 'rita';
select pg_temp.must_fail(
    'insert into evidence select gen_random_uuid(), id, sha256(''a''), sha512(''a''), 1, ''x'' from cases',
    'row-level security');

set vette.subject = 'mallory';
do $$ begin
    assert (select count(*) from custody_events) = 0, 'outsiders see no custody events';
end $$;

-- Case administration. put() writes a record the way the API does.
create function pg_temp.put(of_case uuid, actor text, action jsonb) returns void language plpgsql as $$
declare
    head record;
    next bigint;
    prev bytea;
    body text;
begin
    select * into head from custody_head(of_case);
    next := coalesce(head.seq + 1, 0);
    prev := coalesce(head.hash, decode(repeat('00', 32), 'hex'));
    body := jsonb_build_object(
        'seq', next, 'case_id', of_case, 'at', now(), 'actor', actor, 'action', action);
    insert into custody_events (case_id, seq, prev_hash, hash, body) values (of_case, next, prev,
        sha256(convert_to(E'vette.custody.v1\n', 'UTF8') || prev || convert_to(body, 'UTF8')), body);
end
$$;
create function pg_temp.opened(reference text) returns jsonb language sql
    return jsonb_build_object('type', 'case_opened', 'reference', reference, 'title', reference);
create function pg_temp.added(subject text, role text) returns jsonb language sql
    return jsonb_build_object(
        'type', 'member_added', 'subject', subject, 'name', initcap(subject), 'role', role);
create function pg_temp.removed(subject text) returns jsonb language sql
    return jsonb_build_object('type', 'member_removed', 'subject', subject);
\set c '\'00000000-0000-0000-0000-0000000000c1\''

set vette.subject = 'ada';
begin;
select pg_temp.put(:c, 'ada', pg_temp.opened('A-1'));
select pg_temp.put(:c, 'ada', pg_temp.added('lee', 'lead'));
commit;
select pg_temp.put(:c, 'ada', pg_temp.added('rita', 'reviewer'));
do $$ begin
    assert (select count(*) from cases) = 3, 'administrators see every case';
    assert (select count(*) from custody_events) = 0, 'but no custody records';
    assert (select count(*) from evidence) = 0, 'and no evidence';
end $$;
select pg_temp.must_fail(
    'select pg_temp.put(gen_random_uuid(), ''ada'', pg_temp.opened(''A-2''))', 'needs a lead');
select pg_temp.must_fail(
    format('select pg_temp.put(%L, ''ada'', pg_temp.added(''ada'', ''auditor''))', :c),
    'nobody can add themselves');
select pg_temp.must_fail(
    format('select pg_temp.put(%L, ''ada'', pg_temp.added(''eve'', ''analyst''))', :c),
    'nobody with that subject and name');
select pg_temp.must_fail(
    format('select pg_temp.put(%L, ''ada'', pg_temp.added(''lou'', ''analyst'') || ''{"name": "Alice"}'')', :c),
    'nobody with that subject and name');
select pg_temp.must_fail(
    format('select pg_temp.put(%L, ''ada'', pg_temp.removed(''lou''))', :c), 'not a member');
select pg_temp.must_fail(
    format('select pg_temp.put(%L, ''ada'', ''{"type": "evidence_ingested"}'')', :c),
    'row-level security');
select pg_temp.must_fail(
    'insert into case_members select id, ''lou'', ''lead'' from cases', 'permission denied');
select pg_temp.must_fail(
    'insert into administrators (subject) values (''lou'')', 'permission denied');
select pg_temp.must_fail(
    'insert into people (subject, username, name) values (''x'', ''x'', ''X'')', 'row-level security');

set vette.subject = 'rita';
select pg_temp.must_fail(
    format('select pg_temp.put(%L, ''rita'', pg_temp.added(''lou'', ''lead''))', :c),
    'only a lead or an administrator');
select pg_temp.must_fail(
    'select pg_temp.put(gen_random_uuid(), ''rita'', pg_temp.opened(''A-2''))',
    'only an administrator');

set vette.subject = 'mallory';
do $$ begin
    assert (select count(*) from custody_head('00000000-0000-0000-0000-0000000000c1')) = 0,
        'outsiders cannot learn a head';
end $$;

set vette.subject = 'lee';
select pg_temp.must_fail(
    format('select pg_temp.put(%L, ''lee'', pg_temp.removed(''lee''))', :c), 'needs a lead');
select pg_temp.must_fail(
    format('select pg_temp.put(%L, ''ada'', pg_temp.added(''lou'', ''lead''))', :c),
    'row-level security');
select pg_temp.put(:c, 'lee', pg_temp.added('lou', 'lead'));
do $$ begin
    assert (select count(*) from case_members where case_id = '00000000-0000-0000-0000-0000000000c1') = 3,
        'members see their colleagues';
end $$;
select pg_temp.put(:c, 'lee', pg_temp.removed('lee'));
do $$ begin
    assert (select array_agg(reference) from cases) = array['T-1'], 'leaving ends access at once';
end $$;

set vette.subject = 'lou';
do $$ begin
    assert (select count(*) from custody_events) = 5, 'every change left a record';
end $$;

-- The owner is stopped by triggers too. A superuser can still disable them.
reset role;
select pg_temp.must_fail('update custody_events set body = body', 'append-only');
select pg_temp.must_fail('delete from custody_events', 'append-only');
select pg_temp.must_fail('truncate custody_events', 'append-only');
select pg_temp.must_fail(
    'insert into custody_events select case_id, (select max(seq) + 1 from ledger), hash, hash, body from ledger order by seq desc limit 1',
    'custody_');
