create table if not exists surface_order (
  one boolean primary key default true check (one),
  born bigint not null default (random() * 1e15)::bigint,
  -- Changes before this may have been cleared away.
  floor xid8 not null default pg_current_xact_id()
);
insert into surface_order default values on conflict do nothing;

create table if not exists surface_changes (
  at xid8 not null default pg_current_xact_id(),
  topic text not null,
  made timestamptz not null default now()
);
create index if not exists surface_changes_at on surface_changes (at);

-- Call it in the transaction that makes the change, or from a trigger.
create or replace function surface_changed(variadic topics text[]) returns void language sql as
$$ insert into surface_changes (topic) select distinct unnest(topics) $$;

create or replace function surface_clear(older interval) returns void language sql as $$
  with gone as (delete from surface_changes where made < now() - older returning at)
  update surface_order set floor = greatest(floor, (select (max(at)::text::numeric + 1)::text::xid8 from gone)) where exists (select from gone)
$$;
