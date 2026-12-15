# 6. Implementation and Prototyping

The prototype is a Cargo workspace of six services — order, inventory, payment,
loyalty, notification and feed — each owning a Postgres schema, communicating
over Redis Streams, starting with one `docker compose up`.

## 6.1 Consistency across Order, Payment and Inventory

**The saga is orchestration whose plan is data rather than code.** In the usual
orchestration one service holds the sequence in a method and knows every other
service's name. Here the sequence is a JSON template copied onto a slip that
carries it, and the order service mentions no other service anywhere.

```rust
pub struct Slip {
    pub itinerary: String,        // which template routed this order
    pub direction: Direction,     // FORWARD or UNWINDING
    pub remaining: Vec<Stop>,     // stops not yet made, popped from the front
    pub owed: Vec<Owed>,          // undos now due, popped from the back
    pub visited: Vec<Visit>,      // what each stop did, append-only
    pub payload: serde_json::Value,
}
```

A stop that succeeds leaves a debt behind it if it declared one:

```rust
pub fn advance(&mut self, visit: Visit, undo: Option<String>) {
    let stop = self.remaining.remove(0);
    if let Some(undo) = undo {
        // Pushed on the back, popped from the back. Reverse order is the
        // only ordering of compensations that is ever correct.
        self.owed.push(Owed { service: stop.service, operation: undo });
    }
    self.visited.push(visit);
}
```

A stop that refuses turns the slip round:

```rust
pub fn turn_around(&mut self, reason: String) {
    self.direction = Direction::Unwinding;
    self.failure = Some(reason);
    // Everything still ahead is abandoned, except the stops the template
    // marked as happening either way.
    self.remaining.retain(|stop| stop.always);
}
```

That last line is the fix for a real defect. The first version cleared
`remaining` entirely: the order was cancelled and the stock released correctly,
and the customer was never told, because the confirmation stop had been thrown
away with the route. The `always` flag and its test are in
`crates/platform/src/slip.rs`.

**Compensations** are named by the template, not inferred: `reserve-stock`
declares `release-stock`, `authorise-payment` declares `void-authorisation`,
`award-points` declares `revoke-points`. `send-confirmation` declares none —
an e-mail cannot be unsent — and is marked `always: true` instead.

**Idempotency** is a business key and a unique constraint. The order service
deduplicates on the client's `idempotency-key` header; every other service
deduplicates on `order_id`, the primary key of its own table. Inventory asks
first whether a hold exists and, if so, returns the same answer and claims the
same undo. Releasing an already-released hold answers `ALREADY_RELEASED`,
because a compensation that cannot be run twice is not a compensation.

**The broker's part:** a consumer group per service hands each stop to exactly
one worker; `XACK` happens only after the database transaction commits, so a
crash means redelivery rather than loss; `XAUTOCLAIM` reclaims a stop whose
worker died.

![**Figure 9** The same basket posted twice with one idempotency key is one order.](evidence/screenshots/06_idempotent.png)

## 6.2 Containers, and what production adds

```dockerfile
FROM rust:1.90-slim AS build
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --workspace && \
    mkdir -p /out && cp target/release/*-service /out/

FROM gcr.io/distroless/cc-debian12:nonroot AS order
COPY --from=build /out/order-service /usr/local/bin/order-service
EXPOSE 9680
ENTRYPOINT ["/usr/local/bin/order-service"]
```

*Base image and multi-stage.* `rust:1.90-slim` builds; `distroless/cc` runs.
The runtime has libc and nothing else, so an image is 53.6 MB of which 4.4 MB
is the binary and the attack surface is what we compiled. The compiler, source
and build cache stay in the builder stage, and cache mounts keep stage one of
the pipeline at four minutes.

*Non-root.* `:nonroot` runs as uid 65532; there is no `USER` instruction
because there is no shell to switch with.

*Health checks.* There are deliberately none in the Compose file, which is the
choice most worth justifying. A Docker `HEALTHCHECK` runs *inside* the
container, and these containers have no shell or HTTP client to run one with.
Adding both to every image would undo the reason for distroless. Instead the
check is made from outside: `scripts/wait_ready.sh` polls `/health/ready` on
each port, which is exactly what Fly's `[[http_service.checks]]` does in
production. "Ready" means the same thing in both places, and the image stays
empty.

*Configuration.* Every service reads `DATABASE_URL`, `REDIS_URL`,
`SERVICE_PORT` and `RUST_LOG` from the environment, with no file and no default
that would work in production by accident.

![**Figure 10** What one command starts, and what must pass before anything is promoted.](diagrams/out/prototype.png)

![**Figure 11** Eight containers, and the six images the pipeline would promote.](evidence/screenshots/01_compose_up.png)

Production adds a registry holding digests by commit SHA, Fly Machines for
scheduling, probes and canaries, managed Postgres with point-in-time recovery,
managed Redis with append-only persistence, Axiom and Grafana Cloud for the
signals in §4.2, and `flyctl secrets` rather than anything in the repository.

## 6.3 Evidence, and an honest reading of it

`cargo test --workspace` runs 27 tests; `scripts/smoke.sh` makes 55 assertions
against the running platform and is green.

![**Figure 12** One checkout under checkout.v2: three stops, and loyalty answering 404 because the route never went there.](evidence/screenshots/03_checkout.png)

![**Figure 13** A step added to checkout with no deployment. The same basket now visits loyalty, the rate is the one the template fixed, and neither service has restarted.](evidence/screenshots/04_switch.png)

![**Figure 14** A declined card. The slip turns round, the hold is released, the stock is back, and the customer is told why.](evidence/screenshots/05_unwind.png)

![**Figure 15** The read path, and the cursor the recommendation model reads it by.](evidence/screenshots/07_feed.png)

**What it proves.** That the route is data: Figure 13 shows a basket visiting
four services where a moment earlier it visited three, with nothing rebuilt and
no process restarted. That a saga unwinds without an orchestrator: Figure 14
shows the slip paying its one debt and still making the stop marked `always`.
And that the read path cannot touch checkout: Figure 15 shows a cursor the
model pulls, with nothing in checkout waiting.

**Where it falls short.** There is no authentication, so the partner API of
§2.1 is designed and not built. The acquirer is a local function declining
anything over €950; a real provider's timeouts and duplicate authorisations are
the hard part and are absent. The integration tests of §3.2 are specified, not
written. The slip is carried in full on every hop, fine at 2 KB and not at a
hundred times the volume. And a suite passing on a laptop in forty seconds says
nothing about 1,950 orders an hour.

**What I would change first.** Put the payload in object storage and carry a
reference, so a growing basket cannot grow the message. Make the active-route
change an operator-token endpoint with an audit record. And hold 1,950 orders
an hour against staging for an hour, because every capacity number here is
arithmetic rather than measurement, and the Black Friday in the case is what
arithmetic looks like when it is wrong.
