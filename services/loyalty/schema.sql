-- Loyalty points. This service was added to checkout after the platform was
-- running, by editing an itinerary rather than by changing the order service.
create table if not exists ledger (
    order_id    text primary key,
    customer_id text not null,
    points      integer not null,
    state       text not null,
    awarded_at  timestamptz not null default now(),
    revoked_at  timestamptz
);
create index if not exists ledger_customer on ledger (customer_id);
