# 2. Scalable System Design

## 2.1 Nine services, and the four a checkout touches

Table: Services by business capability, with the data each one owns.

| Service | Responsibility | Data owned | Store |
| --- | --- | --- | --- |
| Catalogue | Products, prices, media | Product records | Postgres `catalogue`, Redis read cache |
| Order | Baskets, orders, itineraries, slips | Orders, slips, route templates | Postgres `orders` |
| Inventory | Stock levels and holds | Stock, holds | Postgres `stock` |
| Payment | Authorisations and refunds | Authorisations, provider references | Postgres `auths` |
| Loyalty | Points | Ledger | Postgres `points` |
| Notification | What the customer is told | Messages sent | Postgres `messages` |
| Identity | Customers, consent, partner tokens | Customers, scopes | Postgres `identity` |
| Feed | The read path out of checkout | Append-only event log | Postgres `events`, object storage archive |
| Recommendation | The data team's Python model | Model artefacts, derived features | Object storage, its own Postgres |

Nine services and fourteen people is two services per owning pair, the limit of
what this team can carry. Catalogue and Identity are extracted last.

![**Figure 1** Target architecture. Checkout is four stops on one spine; the recommendation feature reads a feed and cannot reach checkout at all.](diagrams/out/network.png)

The AI Recommendation service sits off the read path and nowhere else. The
order service writes one event per settled order to `maltashop:events`; the
feed consumes that stream into an append-only log with a monotonic sequence
number; the Python model reads it over HTTP with a cursor — `GET
/events?after=<seq>&limit=<n>` — and keeps its own position. The model can be
down for a day or be rewritten and checkout does not notice, because nothing in
checkout waits for the feed. That is "must never slow down or break checkout"
answered structurally rather than by promising to be careful.

Customer requests are authenticated at the gateway against Identity, which
exchanges a session for a short-lived token. Partner requests carry a
per-retailer token with explicit scopes, so retailer P-017 holding
`catalogue:read orders:write` is data in Identity rather than code in nine
services.

## 2.2 Four patterns, and the one the version turns on

**Routing slip (Hohpe and Woolf, 2003).** A checkout is not a method that calls
four services in order. It is a document listing the stops it still has to
make, and that document travels with the work.

![**Figure 2** The slip. Three lists and a direction; the only state a checkout has.](diagrams/out/slip.png)

The consequence worth having is that **the route is data**. The order service
contains no mention of inventory, payment, loyalty or notification; it reads a
JSON template and copies the stops onto the slip. Adding a step to checkout is
an edit to a file:

```
{ "service": "loyalty", "operation": "award-points",
  "undo": "revoke-points", "settings": { "points_per_euro": 2 } }
```

![**Figure 3** The same slip, routed two ways. A refusal reverses the line rather than raising an alarm.](diagrams/out/journey.png)

![**Figure 4** The route, printed out of a running platform. Both templates are published; one is active.](evidence/screenshots/02_itinerary.png)

**Database per service.** Nine services, nine schemas, none reading another's.
This is what makes the seven-week payment story impossible to repeat:
payment's tables are unreachable from the order service, so changing them
cannot break it.

**API gateway.** One edge for storefront, mobile and thirty retailers. It
terminates TLS, validates tokens against Identity and rate-limits per partner;
without it, thirty retailers' access rights would be implemented nine times.

**Publish–subscribe.** One event per settled order, with no subscriber list in
the publisher. The feed consumes it today; a fraud check can consume it
tomorrow without anyone editing the order service.

Table: The interaction matrix. Where a caller waits, and why.

| From | To | Mode | Why |
| --- | --- | --- | --- |
| Gateway | Order | Synchronous | A shopper is waiting for an order number |
| Order | Inventory, Payment, Loyalty, Notification | Asynchronous | A checkout stop must survive the next service being restarted |
| Inventory, Payment, Loyalty | next stop | Asynchronous | The slip names the next stop; nobody waits for it |
| Payment | Card acquirer | Synchronous | The provider's API is request–response and the answer decides the route |
| Order | Feed | Asynchronous | The read path must never be able to slow a checkout |
| Recommendation | Feed | Synchronous, polled | The model pulls on its own schedule with a cursor |
| Gateway | Identity | Synchronous | A token is validated before the request is admitted |

The only synchronous hops are where somebody is genuinely waiting: a shopper at
the gateway, and the acquirer, whose answer decides whether the slip goes on or
turns round.

## 2.3 Four of the twelve factors, and one this design bends

*IV, backing services.* Postgres and Redis are attached resources named by
`DATABASE_URL` and `REDIS_URL`, so the same binary runs against a laptop's
Compose stack and against managed Postgres and Upstash, with no conditional
code.

*V, build, release, run.* Six images are built once on the commit and tagged
with its SHA; staging and production are releases of the same digest with
different configuration, so what was tested is what runs.

*VIII, concurrency.* Each service is a process reading its own consumer group.
Scaling payment during a sale means starting more payment machines, and the
group hands each slip to exactly one of them. There is no coordinator.

*XI, logs as event streams.* Every service writes one JSON object per line to
stdout and never opens a file — the direct answer to the case's logs on local
disks.

The factor this design bends is *X, dev/prod parity*. Locally one Postgres
container holds six schemas; in production there is managed Postgres with
replicas. Schema isolation matches, failover behaviour does not, and nobody can
reproduce replica lag on a laptop. The mitigation is that staging runs the
production topology and the gate runs there too, so the first encounter with a
replica is not in production. It is a real gap, stated rather than papered
over.
