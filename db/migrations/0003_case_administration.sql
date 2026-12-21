-- A custody record is the only way to open a case or change who is on it. vette_app
-- still has no grant to write cases or case_members: the triggers below do that while
-- they accept the record, so access cannot change without a trace.
-- See docs/case-administration.md.

-- Everyone who has signed in. Until then Vette does not know their subject, so they
-- cannot be added to a case.
create table people (
    subject       text primary key check (subject <> ''),
    username      text not null,
    name          text not null check (name <> ''),
    last_seen_at  timestamptz not null default now()
);

-- Appointed on the server with `vette-api administrator`. vette_app has no grant here.
create table administrators (
    subject   text primary key references people,
    added_at  timestamptz not null default now()
);

alter table people enable row level security;
create policy signed_in_reads on people for select to vette_app
    using (current_subject() is not null);
create policy own_entry on people for insert to vette_app
    with check (subject = current_subject());
create policy own_changes on people for update to vette_app
    using (subject = current_subject());
grant select, insert, update (username, name, last_seen_at) on people to vette_app;

-- These run with the owner's rights: a policy on case_members cannot query
-- case_members itself without recursing.
create function is_administrator() returns boolean
    language sql stable security definer set search_path = public, pg_temp
    return exists (select from administrators where subject = current_subject());

create function my_role(of_case uuid) returns text
    language sql stable security definer set search_path = public, pg_temp
    return (select role from case_members where case_id = of_case and subject = current_subject());

-- Who is on a case, leads first. Follows the policies of whoever asks.
create function case_people(of_case uuid) returns json language sql stable
    return (
        select coalesce(json_agg(json_build_object(
            'subject', m.subject, 'name', coalesce(p.name, m.subject), 'role', m.role)
            order by m.role <> 'lead', p.name), '[]')
        from case_members m left join people p on p.subject = m.subject
        where m.case_id = of_case);

-- Enough to extend a chain, for administrators who may not read it.
create function custody_head(of_case uuid) returns table (seq bigint, hash bytea)
    language sql stable security definer set search_path = public, pg_temp
begin atomic
    select e.seq, e.hash from custody_events e
    where e.case_id = of_case and (is_administrator() or my_role(of_case) is not null)
    order by e.seq desc limit 1;
end;

-- It has to see the whole chain, whoever is writing.
alter function check_custody_link() security definer set search_path = public, pg_temp;

-- Before the insert, because the record refers to the case.
create function open_case() returns trigger
    language plpgsql security definer set search_path = public, pg_temp as $$
begin
    if not is_administrator() then
        raise exception 'only an administrator can open a case'
            using errcode = 'insufficient_privilege';
    end if;
    insert into cases (id, reference, title) values (
        new.case_id,
        new.body::jsonb -> 'action' ->> 'reference',
        new.body::jsonb -> 'action' ->> 'title');
    return new;
end
$$;
create trigger open_case before insert on custody_events for each row
    when (new.body::jsonb -> 'action' ->> 'type' = 'case_opened')
    execute function open_case();

-- After the insert, so that the policies below still see a lead who is leaving as one.
create function change_member() returns trigger
    language plpgsql security definer set search_path = public, pg_temp as $$
declare
    action jsonb := new.body::jsonb -> 'action';
begin
    if not is_administrator() and my_role(new.case_id) is distinct from 'lead' then
        raise exception 'only a lead or an administrator can change members'
            using errcode = 'insufficient_privilege';
    end if;
    if action ->> 'type' = 'member_removed' then
        delete from case_members where case_id = new.case_id and subject = action ->> 'subject';
        if not found then
            raise exception 'not a member' using errcode = 'no_data_found';
        end if;
        return null;
    end if;
    if action ->> 'subject' = current_subject() then
        raise exception 'nobody can add themselves' using errcode = 'insufficient_privilege';
    end if;
    -- A record that named someone else would mislead whoever reads it later.
    if not exists (
        select from people where subject = action ->> 'subject' and name = action ->> 'name'
    ) then
        raise exception 'nobody with that subject and name has signed in'
            using errcode = 'foreign_key_violation';
    end if;
    insert into case_members (case_id, subject, role)
        values (new.case_id, action ->> 'subject', action ->> 'role');
    return null;
end
$$;
create trigger change_member after insert on custody_events for each row
    when (new.body::jsonb -> 'action' ->> 'type' in ('member_added', 'member_removed'))
    execute function change_member();

-- At commit, so that a case and its first lead can arrive as two records.
create function keep_a_lead() returns trigger
    language plpgsql security definer set search_path = public, pg_temp as $$
begin
    if not exists (select from case_members where case_id = new.case_id and role = 'lead') then
        raise exception 'a case needs a lead' using errcode = 'restrict_violation';
    end if;
    return null;
end
$$;
create constraint trigger keep_a_lead after insert on custody_events
    deferrable initially deferred for each row
    when (new.body::jsonb -> 'action' ->> 'type' in ('case_opened', 'member_removed'))
    execute function keep_a_lead();

-- Records carry the name of whoever is signed in, and nobody else's.
drop policy member_records on custody_events;
create policy member_records on custody_events for insert to vette_app
    with check (my_role(case_id) is not null and body::jsonb ->> 'actor' = current_subject());
create policy administrator_records on custody_events for insert to vette_app
    with check (
        is_administrator()
        and body::jsonb ->> 'actor' = current_subject()
        and body::jsonb -> 'action' ->> 'type' in ('case_opened', 'member_added', 'member_removed'));

-- Administrators see that a case exists and who is on it, and nothing from inside it.
create policy administrator_reads on cases for select to vette_app
    using (is_administrator());
create policy colleagues on case_members for select to vette_app
    using (is_administrator() or my_role(case_id) is not null);
