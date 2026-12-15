# 4. Fly.io, because nobody here has run Kubernetes

Date: 2026-03-16
Status: accepted

## Context

Six services need somewhere to run, with health checks, rolling releases, a
rollback, secrets and TLS. The obvious industry answer is Kubernetes. Nobody at
MaltaShop has run Kubernetes in production, and operations is two people.

## Decision

Fly.io. A service is a Docker image, a TOML file and `flyctl deploy`. Health
checks, canary releases, rollback, secrets and certificates are platform
features rather than YAML we would own.

## Consequences

The thing we are buying is the absence of a cluster to operate. The thing we
are giving up is portability: `fly.toml` is not a manifest another platform
reads, and a migration would mean rewriting the deployment layer. Six TOML
files is a small enough thing to rewrite that this is an acceptable trade for
not making two people learn to run a control plane.

Managed Postgres and managed Redis are part of the same decision. The failure
we are most exposed to is not a Fly.io outage; it is a backup nobody tested.
The restore drill is a scheduled item in the operations calendar, quarterly,
and it is the one thing on that calendar that may not be skipped.

Revisit if MaltaShop's compliance position changes. GDPR is satisfied by
keeping data in the EU, which Madrid does; a future requirement to keep it in
Malta specifically would make this decision wrong rather than merely limiting.
