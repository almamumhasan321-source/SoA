# 5. Technical Leadership and Collaboration

## 5.1 Briefing for the board

The CFO is right that microservices are often overkill for a company this size:
most of what is written about them is aimed at firms with four hundred
engineers. We are not copying those firms. We would split the shop into a few
pieces, starting with the piece that keeps costing us money.

Three facts from the past year make the case. Black Friday took the shop down
for two hours. In March a fault in the e-mail code stopped customers buying
anything for fifty minutes, because the e-mail code and the checkout code are
the same program. Adding a second card provider took seven weeks. None of those
is a bug anyone can fix; all three follow from having one program.

What changes: a fault in e-mail would stop e-mail and nothing else; we could
release weekly without taking the shop offline, because we release one small
piece at a time; and during a sale we could give checkout more capacity without
paying for more of everything.

What it costs: hosting rises from about €310 a month to about €1,980, and two
developers spend six weeks learning a new way of working. We buy no licences,
and we do not commit to the vendor's integration platform, which would be a
recurring cost and would put our checkout's design inside someone else's
product.

The risks, honestly: more moving parts to watch with two operations staff,
which is why the plan uses hosted services wherever it can; and a team
learning while delivering.

I am asking for a decision on the first step only — one quarter, two
developers, checkout alone, with the shop running on the current platform
throughout. At the end of it the board sees a working checkout and a real cost,
and can stop.

## 5.2 How fourteen people work on nine services

**Ownership.** Two named owners per service, never one: a holiday is then not
an outage of knowledge. Owners carry the service's SLO, rota and technical
debt, not exclusive write access.

**Git workflow.** One repository, a Cargo workspace, trunk-based as described
in §3.1. Every merge needs an owner's approval for the service changed, and the
pipeline decides whether the change is safe.

**API contracts.** The slip envelope is internal, frozen in
`contracts/stop.envelope.v1.json` and enforced by the tests in §3.2. The
partner API is an OpenAPI document thirty retailers depend on: additive changes
only, and a new version for anything else.

**Documentation and review.** Decisions live in `docs/adr/` beside the code,
reviewed in the same pull request; a one-page catalogue lists each service, its
owners, SLO and escalation. The two operations staff hold the rota, the
platform pair escalate, and six people are in it by month twelve. Every page
produces a blameless review within three working days.

Three operational complexities follow, each with a strategy.

*A monorepo means one change can rebuild six services.* A change to the
`platform` crate redeploys everything depending on it. The strategy: keep it
small, require two owner approvals to change it, and deploy only services whose
artefact digest changed.

*The route can change without a deployment,* which is the point and the danger:
`POST /itineraries/active` changes every later checkout with no pull request in
the way. The strategy: templates are reviewed files, the endpoint selects only
between templates deployed with the code, and in production the call needs an
operator token and is logged.

*Rust skill is concentrated,* and two people in month one is a single point of
failure. The strategy is the ladder in ADR 3 plus a written fallback: if fewer
than four developers are productive in Rust by month six, the rest is written
in PHP against the same slip format, which is JSON on a stream.

## 5.3 Two architecture decision records

**ADR 2: Redis Streams, not the vendor's ESB.**

*Context.* Slips must be delivered without the sender waiting, and the
recommendation feature needs order events in near real time. The vendor offers
an ESB doing routing, transformation and orchestration.

*Decision.* Redis Streams: one stream and one consumer group per service, with
`XAUTOCLAIM` so a stop abandoned by a crashed worker is reclaimed.

*Alternatives and criteria.* The criteria were operational burden for two
staff, cost against a limited budget, and whether the definition of a checkout
stays in version control. The ESB fails the third decisively: its strength is
putting routing in the middle, which moves our checkout into someone's product.
RabbitMQ fails the first. Kafka fails all three — its partitioning is the right
tool two orders of magnitude above this volume, and nobody here has run it.

*Consequences and debt.* Redis Streams is not transactional, so every handler
is idempotent on the order identifier. The debt is `appendfsync everysec`: a
broker failure could lose a second of slips, mitigated by writing the order to
Postgres before publishing its slip.

**ADR 3: Rust, and what it costs twelve PHP developers.**

*Context.* The honest default is the language the team has. Two facts pushed
against it: the March incident was a memory leak taking down an unrelated
feature, and the runtime's memory cost is most of a bill that must absorb ten
times the traffic.

*Decision.* Rust with axum: a 4.4 MB binary in a 53.6 MB image with no shell.

*Alternatives and criteria.* The criteria were retraining cost, hosting cost at
ten times traffic, and how many classes of production fault the language
removes. PHP with Swoole wins the first outright and was rejected for keeping
the runtime whose memory behaviour caused the March incident. Go lost narrowly
on the third, which is not a comfortable reason to choose the harder language:
this is the decision most likely to be wrong.

*Consequences and debt.* The most expensive decision in the plan, which is why
the ladder and the fallback above exist. The debt accepted is a hiring pool in
Malta smaller for Rust than for PHP — a constraint for years, not a quarter.
