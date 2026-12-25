create unlogged table if not exists surface_epoch (
  singleton boolean primary key default true check (singleton),
  epoch bigint not null default floor(random() * 1e15)::bigint,
  floor_xid xid8 not null default pg_current_xact_id()
);
insert into surface_epoch default values on conflict do nothing;

create unlogged table if not exists surface_changes (
  xid xid8 not null default pg_current_xact_id(),
  topic text not null,
  created_at timestamptz not null default now()
);
create index if not exists surface_changes_xid_idx on surface_changes (xid);
create index if not exists surface_changes_created_at_idx on surface_changes (created_at);

create or replace function surface_changed(variadic topics text[]) returns void language sql as $$
  insert into surface_changes (topic) select distinct unnest(topics);
  select pg_notify('surface_changes', '');
$$;

create or replace function surface_clear(older interval) returns void language sql as $$
  with gone as (delete from surface_changes where created_at < now() - older returning xid)
  update surface_epoch
  set floor_xid = greatest(floor_xid, (select (xid::text::numeric + 1)::text::xid8 from gone order by xid desc limit 1))
  where exists (select from gone)
$$;
