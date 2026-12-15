-- No card number is ever stored here, and none is ever sent to this service.
-- The provider holds the card; this table holds its reference and our decision.
create table if not exists authorisations (
    order_id       text primary key,
    state          text not null,
    amount_cents   bigint not null,
    psp_reference  text,
    reason         text,
    decided_at     timestamptz not null default now(),
    voided_at      timestamptz
);
