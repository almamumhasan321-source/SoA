# 1. The route travels with the message

Date: 2026-03-09
Status: accepted

## Context

Checkout touches stock, money, points and the customer's inbox. Those four
things cannot be made to commit together, so something has to decide what
happens in what order, and what to undo when one of them refuses.

The usual two answers both have a cost we did not want to pay. An orchestrator
puts the plan in one service, which then has to know every other service's
name, every operation, and every compensation; adding a step to checkout means
editing, testing and releasing that service. Pure choreography spreads the plan
across six services as a set of event subscriptions, which means the plan is
not written down anywhere and the question "what happens when someone checks
out?" can only be answered by reading six repositories.

MaltaShop's twelve-month plan expects checkout to change: a recommendation
feature, a loyalty scheme, thirty partner retailers with different rules. The
thing we will do most often is add or remove a step.

## Decision

A checkout is a routing slip (Hohpe and Woolf, 2003). The order service builds
a slip from a JSON template, and that slip travels with the work: it carries
the stops still to be made, the undos now owed, and a record of what each stop
did. A service reads the one stop addressed to it, does it, writes down what it
did, and forwards the slip to whatever the slip names next. No service names
another service in its own code.

A template is data. `services/order/itineraries/checkout.v3.json` is four lines
longer than `checkout.v2.json`, and the difference between them is a loyalty
step that no deployed binary knows about.

## Consequences

Adding a step to checkout is an edit to a file and a POST to
`/itineraries/active`. `scripts/smoke.sh` demonstrates this against a running
platform: the same basket visits three services, then four, with nothing
rebuilt in between.

The cost is that the plan is now in two places at once — the template, and the
slip in flight — and a slip issued under v2 keeps travelling under v2 after the
active template changes. That is correct, and it is also the kind of thing that
surprises people, so the order record stores which template routed it and the
support desk is told to read that field first.

The slip is also bigger than an event: about 2 KB for a typical basket, carried
across four hops rather than a 200-byte event carried once. At the traffic in
the plan that is a few megabytes a minute, which is not a cost worth optimising
against the ability to read the plan.
