-- One message per order per template. The unique key is what stops a retried
-- slip from mailing a customer twice.
create table if not exists messages (
    message_id  text primary key,
    order_id    text not null,
    template    text not null,
    subject     text not null,
    body        text not null,
    sent_at     timestamptz not null default now(),
    unique (order_id, template)
);
create index if not exists messages_order on messages (order_id);
