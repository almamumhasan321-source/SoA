-- An append-only copy of the events, with a sequence the recommendation model
-- can resume from. The model never reads the order service's database, which
-- is the whole reason this service exists.
create table if not exists events (
    seq            bigserial primary key,
    event_id       text not null unique,
    event_type     text not null,
    order_id       text,
    correlation_id text,
    occurred_at    timestamptz not null,
    document       jsonb not null,
    received_at    timestamptz not null default now()
);
create index if not exists events_type on events (event_type);

-- Anything that arrived but could not be read. Counted, so an alert can fire
-- on it, and kept, so somebody can look at it.
create table if not exists quarantine (
    id          bigserial primary key,
    raw         text not null,
    reason      text not null,
    received_at timestamptz not null default now()
);
