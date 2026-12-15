# 3. Rust, and what it costs a team of twelve PHP developers

Date: 2026-03-14
Status: accepted

## Context

MaltaShop's twelve developers write PHP. The shop is PHP. The honest default
for a team is the language it already has, and that default was the starting
position for this decision rather than an afterthought.

Two facts pushed against it. The first is the March incident: a memory leak in
the e-mail code took down the whole shop for fifty minutes, because the whole
shop is one process. The second is cost at scale. The twelve-month plan is ten
times today's traffic on a budget the CFO has already called generous, and the
per-request memory cost of the runtime is most of the hosting bill.

## Decision

Rust for the six services, with axum and tokio-postgres. Each service is a
4.4 MB binary in a 53.6 MB distroless image with no shell and no package
manager.

The deciding argument is not speed. It is that the compiler refuses a class of
mistake that a small team cannot otherwise afford to find in production, and
that a service which cannot leak memory the way the March incident leaked it is
worth a retraining budget.

## Consequences

This is the most expensive decision in the plan and the one most likely to
fail. Twelve developers who write PHP cannot be asked to write Rust in a
quarter. The plan is therefore:

- The storefront stays PHP. It is not being rewritten, and it is where ten of
  the twelve developers keep working for the first six months.
- Two developers move to the platform team in month one, with a six-week
  structured course and a mentor. They write the inventory service first,
  because it is the smallest.
- Two more join every quarter. By month twelve, six of the twelve have shipped
  Rust to production, which is enough for an on-call rota that is not two
  people deep.
- The `platform` crate exists so that a service is three hundred lines of its
  own logic. The worker loop, the slip, the stream handling and the logging are
  written once and reviewed hard. A developer learning the language writes
  handlers, not infrastructure.

If, at month six, fewer than four developers are productive in Rust, the
remaining services are written in PHP against the same slip format, which is
JSON on a Redis stream and has no Rust in it. That fallback is why the slip was
specified as a document rather than as a shared library.
