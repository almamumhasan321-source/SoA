# MaltaShop — checkout as a routing slip

A working prototype of the architecture proposed in the accompanying report.
Six services, one Redis spine, one Postgres cluster with a schema each.

The one idea everything else follows from: **a checkout is not a method that
calls four services in order; it is a document that lists the stops it still
has to make, and that document travels with the work.** Adding a step to
checkout is an edit to a JSON file, not a change to any service.

## Run it

Needs Docker and `jq`.

```
docker compose up -d
bash scripts/wait_ready.sh
bash scripts/smoke.sh
```

`smoke.sh` makes 55 assertions against the running platform and is the gate the
delivery pipeline runs. `cargo test --workspace` runs the 27 unit tests, which
need nothing running.

## See the claim

With the platform up:

```
# what the active route is, and what the alternatives are
curl -sS localhost:9680/itineraries | jq

# a checkout under it
curl -sS -X POST localhost:9680/orders \
  -H 'content-type: application/json' -H 'idempotency-key: demo-1' \
  -d '{"customer_id":"MT-G-4406","channel":"WEB",
       "items":[{"sku":"CHR-RATTAN","quantity":2},{"sku":"PLT-CERAM","quantity":1}]}'

# add a step to checkout. No build, no restart.
curl -sS -X POST localhost:9680/itineraries/active \
  -H 'content-type: application/json' -d '{"itinerary":"checkout.v3"}'

# the same basket, now visiting loyalty as well
curl -sS -X POST localhost:9680/orders \
  -H 'content-type: application/json' -H 'idempotency-key: demo-2' \
  -d '{"customer_id":"MT-G-4406","channel":"WEB",
       "items":[{"sku":"CHR-RATTAN","quantity":2},{"sku":"PLT-CERAM","quantity":1}]}'

# and what it actually did, in order
curl -sS localhost:9680/orders/<order_id>/slip | jq '.visited'
```

## Layout

```
crates/platform/        the slip, the stream, the worker loop, logging
  src/slip.rs           the three lists and the direction. Start here.
  src/worker.rs         the loop every service runs. Written once.
services/order/         builds slips from templates; the only service with a route table
  itineraries/*.json    the routes themselves
services/inventory/     reserve-stock, release-stock
services/payment/       authorise-payment, void-authorisation
services/loyalty/       award-points, revoke-points
services/notification/  send-confirmation
services/feed/          the read path: one event per settled order, read by cursor
scripts/smoke.sh        the gate
docs/adr/               why the four decisions that are hard to reverse were made
```

## Ports

| service | port | | service | port |
| --- | --- | --- | --- | --- |
| order | 9680 | | notification | 9684 |
| inventory | 9681 | | feed | 9685 |
| payment | 9682 | | Postgres | 5441 |
| loyalty | 9683 | | Redis | 6381 |

## What this prototype does not do

No authentication, no TLS, no partner tokens: the partner API is designed in
the report and is not built here. The card acquirer is a local decision
function, not a real provider — `services/payment/src/decision.rs` declines
anything over €950 and any cardholder matching `MT-X-*`, which is enough to
demonstrate the return journey and nothing more. The e-mail provider is a row
in a table.

The slip is carried in full on every hop, which is fine at this size and would
not be at a hundred times it. The note in `docs/adr/0001` says what would
change.
