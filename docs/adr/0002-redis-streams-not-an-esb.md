# 2. Redis Streams, and not the ESB the vendor is selling

Date: 2026-03-11
Status: accepted

## Context

An integration vendor has offered MaltaShop an ESB-based SOA platform. It would
do message routing, transformation and orchestration in one place, with a
graphical designer, and the vendor would support it.

We also need a broker of some kind: a slip has to be delivered to the next
service without the previous one waiting, and the recommendation feature needs
browsing and order events in near real time.

## Decision

Redis Streams, with one stream per service (`maltashop:stop:<service>`), one
consumer group per service, and `XAUTOCLAIM` on start-up so that a stop a
crashed worker had taken is picked up by its replacement.

Not the ESB. The ESB's own strength is the problem: it puts routing and
transformation in the middle, so the plan for a checkout would live in the
vendor's designer rather than in a file under our version control, reviewed in
the same pull request as the code it routes. That is the exact coupling this
architecture exists to avoid, and the team that would own it is two operations
staff.

Not Kafka either. Kafka's retention and partitioning are the right tools at a
volume we do not have, and nobody here has run it. Redis is already a thing the
team understands, Upstash runs it for us, and the whole platform's throughput
at the twelve-month target is under two thousand checkouts an hour.

## Consequences

Redis Streams is not a transactional broker. A worker acknowledges a stop only
after its own database write has committed, which means a stop can be delivered
twice and every stop handler must be idempotent on the order id. That is
enforced by a unique constraint per service rather than by trust.

A stream entry that cannot be parsed is moved to a quarantine stream and
acknowledged, rather than retried forever. `scripts/smoke.sh` asserts the
quarantine is empty at the end of a run, so a change that starts producing
rubbish fails the gate rather than filling a queue nobody is watching.

If MaltaShop's volume reaches the point where Redis memory is the constraint —
roughly two orders of magnitude from here — the stop streams are the only thing
that would have to move, because no service knows how its slip arrived.
