-- The order service owns these tables and nothing else connects to this
-- database. The slip column is the whole history of a checkout: where it went,
-- what each stop said, and what it had to give back.
create table if not exists orders (
    order_id        text primary key,
    reference       text not null unique,
    customer_id     text not null,
    channel         text not null,
    partner_id      text,
    state           text not null,
    total_cents     bigint not null,
    itinerary       text not null,
    correlation_id  text not null,
    failure_reason  text,
    created_at      timestamptz not null default now(),
    settled_at      timestamptz
);

create table if not exists order_lines (
    order_id    text not null references orders(order_id) on delete cascade,
    sku         text not null,
    quantity    integer not null check (quantity > 0),
    unit_cents  bigint not null,
    primary key (order_id, sku)
);

-- The slip as it came back, kept so that "where did this order go?" is a
-- single row rather than a search across six services.
create table if not exists slips (
    slip_id     text primary key,
    order_id    text not null,
    document    jsonb not null,
    received_at timestamptz not null default now()
);
create index if not exists slips_order on slips (order_id);

-- A repeated idempotency key returns the first answer rather than placing a
-- second order. The response is stored, not recomputed.
create table if not exists processed_request (
    key          text primary key,
    order_id     text not null,
    response     jsonb not null,
    created_at   timestamptz not null default now()
);

-- Which template new orders are routed by. One row, changed by an operator.
create table if not exists active_itinerary (
    only_one    boolean primary key default true check (only_one),
    name        text not null,
    version     integer not null,
    changed_at  timestamptz not null default now()
);
