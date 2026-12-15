# 3. Lifecycle and Delivery Management

## 3.1 From git push to production, for the Order service

![**Figure 5** The pipeline. Six stops, one gate, and a return leg that sends work back to the person who pushed it.](diagrams/out/pipeline.png)

A push to a branch runs stages one to four. A merge to `main` runs all six.

1. **Build.** `cargo build --release` for the workspace.
2. **Test.** 27 unit and contract tests that need nothing running, plus `cargo
   clippy -- -D warnings` and `cargo fmt --check`, which are gates rather than
   advice.
3. **Image.** Six images built once, tagged with the commit SHA. Never
   `latest`.
4. **Smoke.** Those images are started with Compose and `scripts/smoke.sh`
   makes 55 assertions against them. This is the gate: if one fails, no digest
   is pushed.
5. **Staging.** `flyctl deploy --image <digest> --strategy immediate`, then the
   same smoke suite against the production topology.
6. **Production.** A manual approval, then the same digest with `--strategy
   canary`.

Branching is trunk-based: short branches merged within two days, behind a flag
if unfinished. With twelve developers in one repository, long-lived branches
would produce the integration pain the three-week cadence currently hides.

"Build once, promote everywhere" is enforced by the pipeline's shape rather
than by a rule: stage three produces digests and stages five and six name them.
There is no `docker build` after stage three, so a difference between staging
and production cannot be a different artefact. It can still be different
configuration, which is why a diff of the two is on the release checklist.

**Continuous delivery, not continuous deployment, for now.** Every merge
reaches staging automatically and is one approval from production. The approval
stays nine months because there is no change-failure history yet to say the
gate is good enough. The condition for removing it is written down: three
consecutive months under a 15% change failure rate.

## 3.2 Testing the Order service

Table: The test pyramid for the Order service, and where each level runs.

| Level | What is tested | Count | Runs at |
| --- | --- | --- | --- |
| Unit | Slip mechanics: advance, turn-around, debts in reverse, the `always` stop | 7 | Stage 2 |
| Unit | Route building: a template becomes a slip, and an in-flight slip is not re-routed | 2 | Stage 2 |
| Contract | The stop envelope, from both sides | 1 + 3 | Stage 2 |
| Integration | Order against a real Postgres and Redis, with testcontainers | 9, specified but not yet written | Stage 2 |
| End-to-end | `scripts/smoke.sh` against the whole platform | 55 assertions | Stages 4 and 5 |

The integration row is a gap, listed as one rather than as a number that
exists. The base is wide and fast because the interesting logic is pure: the
slip is a data structure with no I/O, so "what happens when the third stop
refuses?" is a unit test running in microseconds.

**The contract test between Order and Inventory.** The two services agree on
`contracts/stop.envelope.v1.json`, a real slip copied out of a running platform
as it was delivered to inventory. Two tests read it. The producer's test, in
the order service, asserts that what it builds today still carries every key
the file has and copies the route exactly. The consumer's test, in inventory,
asserts that it can still deserialise the file, that the stop addressed to it
is `reserve-stock`, and that it finds `payload.lines`.

That is a consumer-driven contract test in the sense that matters: the
consumer's expectations are executable and fail in the pull request that breaks
them. A third assertion on the inventory side is really a design test — it
records that inventory reads `lines` and nothing else, so a change that starts
reading the order total must justify itself in review.

## 3.3 Deployment strategy for the Payment service

Table: Three strategies, judged for a service that moves money.

| Strategy | What it costs | What it risks |
| --- | --- | --- |
| Rolling | Nothing extra | Both versions serve real payments for the whole roll; a bad release is discovered one authorisation at a time |
| Blue–green | Double capacity during the switch | All traffic moves at once, so a bad release is a full outage until the switch is reversed |
| Canary | One extra machine, and a wait | Slowest of the three, about four minutes |

**Canary, for Payment.** One machine takes the new digest, serves about 10% of
authorisations and is watched for four minutes against three numbers: the
authorisation success rate, the p99 of the acquirer call, and the count of
slips that turned round. If any leaves its band the release stops with one
machine affected rather than all. Payment is where being wrong costs money
rather than annoyance, so the four minutes are worth paying.

*Rollback.* `flyctl releases rollback` returns to the previous digest in about
forty seconds. Two things make that safe. Payment's schema changes are additive
only — a column is added in one release and read in the next, never both — so
the old binary still runs against the new schema. And a slip in flight when the
machine was replaced is redelivered by the consumer group after its visibility
timeout, so a rollback mid-checkout loses no work. The runbook's first line is
"roll back first, diagnose second".

Table: DORA metrics, with MaltaShop's baseline and the twelve-month target.

| Metric | Baseline today | Target | How it is measured |
| --- | --- | --- | --- |
| Deployment frequency | 0.33 a week (every three weeks) | 5 a week | Count of production releases, from Fly's release log |
| Lead time for changes | about 11 working days from merge to production | under 1 day | Merge timestamp to release timestamp, per commit |

Both are measurable without new tooling, which is why they were chosen over the
two that need an incident history MaltaShop does not have.

![**Figure 6** One passing run of the gate, on a laptop with a warm build cache, running exactly the stages the pipeline runs.](evidence/screenshots/09_pipeline.png)
