# 4. Operational Excellence and Monitoring

## 4.1 Ten times traffic, and the Kubernetes question

Kubernetes answers a peak with four mechanisms, worth stating precisely before
explaining why MaltaShop should not run one.

Table: What Kubernetes would give checkout, and what each mechanism answers.

| Mechanism | What it does | Which MaltaShop problem it answers |
| --- | --- | --- |
| Deployment and ReplicaSet | Keeps a declared number of Pods alive on a declared image | A dead process replaced without waking anyone |
| Liveness probe | Restarts a container that runs but is stuck | The March leak, caught by the platform |
| Readiness probe | Keeps traffic off a Pod that is alive but not yet serving | A rolling release that does not drop checkouts |
| Requests and limits | Lets the scheduler place Pods; stops one container starving its neighbours | The March leak again, as a memory ceiling |
| Horizontal Pod Autoscaler | Adds replicas when a metric crosses a threshold | Eight times traffic becomes eight times the Pods, not a queue |

All six services would run as Deployments: nothing in them holds state between
requests, because the state of a checkout is on the slip. Postgres and Redis
would not run in the cluster at all — running a database on Kubernetes is a
specialist job and MaltaShop has two operations staff.

**And MaltaShop should not run a cluster.** The risk-reduction answer is not to
train two people and hope, but to buy those four mechanisms without the control
plane. Fly Machines give exactly them: `min_machines_running = 2` is a
ReplicaSet, `[[http_service.checks]]` on `/health/ready` is a readiness probe,
`[[vm]] memory` is a limit, and `fly autoscale` is the HPA. The team learns
probes, limits, replicas and canaries on a platform where getting them wrong
does not also require understanding etcd, and anyone later moving to Kubernetes
arrives already knowing what those four things are for.

Capacity is specific: ten times today's rate is about 1,950 orders an hour.
Two machines per service hold that; a sale runs four each for order, inventory
and payment, left running rather than autoscaled into, because a sale is a date
in a calendar.

## 4.2 Logging, metrics, traces, and one SLO

Every service writes one JSON object per line to stdout, with the same keys:

```
{"time":"2026-03-21T09:14:02.511Z","level":"INFO","service":"inventory",
 "event":"stop.done","correlation_id":"90115613-38e3-45d8-a935-a96f5327655b",
 "order_id":"c9b1706c-3dce-4db8-bb02-0dc375d3781e",
 "slip_id":"70a1ab4f-7188-4635-9cf1-38e6e7c0d8ce",
 "fields":{"operation":"reserve-stock","outcome":"HELD","attempt":1}}
```

`correlation_id` is mandatory, minted at the gateway, carried on the slip and
written by every service that touches it.

Table: The tooling, and why each piece.

| Signal | Tool | Why this one |
| --- | --- | --- |
| Logs | Axiom, shipped from Fly's log stream | No agent to run, and it queries JSON fields directly |
| Metrics | Fly's built-in Prometheus | Already there, already paid for |
| Dashboards and alerts | Grafana Cloud, free tier | Reads both of the above; one query language to learn |
| Traces | OpenTelemetry to Tempo, checkout only | Tracing everything would cost more than it tells us |

![**Figure 7** What is measured, what pages someone, and what they do next.](diagrams/out/watch.png)

**The SLO.** 99.9% of checkouts started in a calendar month reach a settled
state, confirmed or cancelled — an error budget of 43 minutes. Alongside it, a
latency objective: 99% of slips settle within 20 seconds.

Table: Two alerts on that budget.

| Alert | Metric | Threshold | Duration | Severity | First runbook step |
| --- | --- | --- | --- | --- | --- |
| Burning fast | Fraction of the monthly budget consumed | 2% | 1 hour | Page | Read which stop is refusing; if a release went out in the last hour, roll it back before diagnosing |
| Burning slow | Fraction of the monthly budget consumed | 5% | 6 hours | Ticket | Compare unwound slips by reason against the same day last week |

Both alert on budget burn rather than on an error count: one failed checkout at
three in the morning is not worth waking anyone for, and four hundred are.

**The March incident, under this design.** Today's sequence was: customers
complain, somebody notices, somebody logs into two VMs and reads files. Fifty
minutes. Here notification is its own process with a 512 MB limit; the leak
reaches it and the platform restarts it. Checkout is untouched, because its
stop at notification is a message on a stream: the slip waits in the consumer
group and is redelivered. The symptom is late e-mails, not a shop that will not
take orders.

![**Figure 8** One correlation identifier, six services, one query.](evidence/screenshots/08_correlation.png)

The alert that fires is the slow one — checkouts still settle, so availability
holds while latency slips. An engineer sees `stop.retry` climbing for one
service, filters to `service:notification` and reads the restart loop. And
"what happened to order 7f3a?" is one request to `/orders/7f3a/slip`, which
returns `visited[]` in order with timestamps, because the trace of a checkout
is the slip itself rather than something reassembled from six log files.

## 4.3 A service mesh, and why not yet

A mesh puts a sidecar beside every service and moves retries, timeouts, circuit
breaking, mutual TLS and traffic shifting out of the application. The value is
real: those behaviours get implemented once and change without a deployment.

MaltaShop should not adopt one now, for a reason specific to this design rather
than general caution: **there is almost no synchronous service-to-service
traffic for a sidecar to intercept.** The matrix in §2.2 has three synchronous
hops. Two are at the edge, where the gateway already does this work; the third
is Payment calling the acquirer, which is outside any mesh by definition.
Everything inside checkout is a slip on a stream, where retry means redelivery
to the consumer group and a circuit breaker would have nothing to break — the
queue absorbs a slow service by growing, which is the behaviour we want.

The two things a mesh would add are cheaper elsewhere: mutual TLS is Fly's
private WireGuard network, and traffic shifting is the canary of §3.3. So
resilience lives in the worker loop and the gateway — three attempts with
exponential backoff, a visibility timeout that redelivers an abandoned stop, a
quarantine stream for unparseable messages, and a per-partner rate limit.
Revisit when synchronous calls appear in the matrix; if they never do, nobody
here ever has to learn to debug a sidecar.
