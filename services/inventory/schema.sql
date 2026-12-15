-- Stock, and the holds placed against it. The order identifier is the key of a
-- hold, which is what makes "reserve this twice" mean "reserve this once".
create table if not exists stock (
    sku         text primary key,
    description text not null,
    on_hand     integer not null check (on_hand >= 0),
    reserved    integer not null default 0 check (reserved >= 0)
);

create table if not exists holds (
    order_id    text primary key,
    state       text not null,
    reason      text,
    placed_at   timestamptz not null default now(),
    settled_at  timestamptz
);

create table if not exists hold_lines (
    order_id  text not null references holds(order_id) on delete cascade,
    sku       text not null,
    quantity  integer not null check (quantity > 0),
    primary key (order_id, sku)
);

insert into stock (sku, description, on_hand) values
    ('CHR-RATTAN',  'Rattan dining chair',         18),
    ('DSK-OAK-120', 'Oak writing desk, 120 cm',     7),
    ('SOF-2ST-LIN', 'Two-seat linen sofa',          4),
    ('BKC-PINE',    'Pine bookcase, five shelves',  52),
    ('PLT-CERAM',   'Glazed ceramic planter',       96),
    ('FLR-LAMP-B',  'Brushed brass floor lamp',     27)
on conflict (sku) do nothing;
