-- Run by db/test.sh after a ledger written by the vette CLI is loaded into the
-- staging table ledger_lines(line text).
\set ON_ERROR_STOP on

create function pg_temp.must_fail(statement text, expected text) returns void language plpgsql as $$
begin
    begin
        execute statement;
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

insert into cases (id, reference, title) select distinct case_id, 'T-1', 'mine' from ledger;
insert into cases (id, reference, title) values (gen_random_uuid(), 'T-2', 'not mine');
insert into case_members select id, 'alice', 'analyst' from cases where reference = 'T-1';
insert into case_members select id, 'rita', 'reviewer' from cases where reference = 'T-1';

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
    select case_id, seq, prev_hash, hash, body from ledger order by seq;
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

-- The owner is stopped by triggers too. A superuser can still disable them.
reset role;
select pg_temp.must_fail('update custody_events set body = body', 'append-only');
select pg_temp.must_fail('delete from custody_events', 'append-only');
select pg_temp.must_fail('truncate custody_events', 'append-only');
select pg_temp.must_fail(
    'insert into custody_events select case_id, (select max(seq) + 1 from ledger), hash, hash, body from ledger order by seq desc limit 1',
    'custody_');
