# 1. Architectural Evolution and Synthesis

## 1.1 Why the monolith cannot reach ten times the traffic

Black Friday reached eight times normal traffic and the site was down for two
hours. One PHP application on two virtual machines scales as one unit, so
giving checkout capacity means giving the catalogue and the e-mail code the
same capacity — and what saturates is a single MySQL instance that cannot be
given ten times anything. In March a memory leak in the e-mail module took the
whole application down for fifty minutes: checkout and e-mail are unrelated by
business logic and related only by being one process. A second payment provider
took seven weeks, because there is no boundary at which anyone can say "this
change cannot affect that". And a manual release every three weeks takes the
shop offline for forty minutes, which weekly would mean a dark shop every
seventh working day.

Microservices answer each specifically: a sale peak is absorbed by scaling the
two services that feel it, the March leak kills notification alone, payment
behind its own data makes entanglement impossible, and releasing one small
service behind a health check removes the forty-minute window.

## 1.2 The monolith, the vendor's ESB and microservices

**Keeping the monolith** is cheap and right for many companies this size. It
fails on two twelve-month goals with no tuning answer: weekly releases with no
downtime, and a recommendation feature reading order events in near real time
without slowing checkout.

**The vendor's ESB** would genuinely solve integration, with a designer and
support. The objections are organisational: the plan for a checkout would live
in the vendor's tool rather than in a file reviewed alongside the code it
routes, which is the exact coupling this design removes; the licence is a
recurring cost against a limited budget; and the people operating it would be
the two operations staff, learning a product rather than a pattern.

**Microservices, incrementally,** is the recommendation. Fourteen people is
enough for four or five service-owning pairs but not fourteen services, so the
design stops at nine. Weekly zero-downtime releases are unreachable without
independent deployment. The arguments against are equally real: nobody has run
Kubernetes, so the design must not need a cluster (§4.1), and two operations
staff cannot carry a platform needing constant attention, so operational
simplicity outranks elegance throughout. The recommendation is a strangler fig
starting with checkout, leaving the storefront in PHP for six months.

## 1.3 What distributed systems take away

*Partial failure.* Once checkout spans four services, payment can be
unreachable while everything else is healthy, and an order is neither placed
nor refused. Every step is therefore a message with an owner and a retry, and
the state of a half-finished checkout is written down rather than held in a
call stack.

*An unreliable network.* A message that timed out may have arrived twice, so
the design assumes at-least-once delivery and makes every operation idempotent
on the order identifier, enforced by a unique constraint.

*Eventual consistency.* MaltaShop must choose which inconsistencies are
acceptable and for how long. Stock held but never released is not, so it is
compensated within seconds and reconciled hourly; a loyalty balance trailing an
order by seconds is, and is invisible.

The new problems are concrete: six deployable units where there was one, a
broker that can now fail, a hold that can outlive its order, an on-call rota
for two people who have never had one, a bill rising from €310 a month to
€1,980, and a question — what happened to this order? — that used to be one SQL query
and is the subject of §4.2.
