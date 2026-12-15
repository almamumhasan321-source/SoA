#!/usr/bin/env python3
"""Draws every figure in the report.

Figure numbers live in NUMBERS below and nowhere else, so renumbering the
report is one edit here rather than six edits in six functions.
"""
import transitkit as tk
from transitkit import (BACK, HAIR, INK, LINE, LOOSE, PAPER, QUIET, RULE, SKETCH, STEM,
                        WHITE)

NUMBERS = {
    "network": 1,
    "slip": 2,
    "journey": 3,
    "pipeline": 5,
    "watch": 7,
    "prototype": 10,
}


def network():
    """Figure 1: the target architecture, drawn as a network with one spine."""
    W, H = 880, 700
    body = [tk.head(W, NUMBERS["network"],
                    "Target architecture: six services on one spine",
                    "Every checkout step is reached the same way, so adding a step adds no new wiring.")]

    body.append(tk.region(44, 128, 792, 408, "MaltaShop platform"))

    # --- who calls in, and who reads out ------------------------------------
    body.append(tk.service(62, 150, 180, 66, "Storefront", ["web and mobile"]))
    body.append(tk.service(262, 150, 210, 66, "Partner API", ["30 retailers", "one token each"]))
    body.append(tk.service(646, 150, 190, 66, "Analytics", ["model training"]))

    # --- the ticket office, and the read path -------------------------------
    body.append(tk.service(62, 256, 410, 80, "order-service",
                           ["POST /orders", "builds the slip from a template"], width=STEM))
    body.append(tk.service(646, 256, 190, 80, "feed",
                           ["maltashop:events", "a cursor, not a queue"]))
    for x in (152, 367):
        body.append(tk.wire(x, 220, x, 252, "ink"))
    body.append(tk.wire(741, 252, 741, 220, "ink"))
    body.append(tk.wire(476, 296, 642, 296, "ink", pattern=LOOSE))
    body.append(tk.label(559, 288, "one event per settled order", size=9, colour=QUIET,
                         mono=True))

    # --- the spine ----------------------------------------------------------
    spine = 404
    body.append(tk.track([(62, spine), (650, spine)], head=False))
    body.append(tk.label(650, spine - 26, "maltashop:stop:<service>", size=10,
                         anchor="end", colour=LINE, mono=True))
    body.append(tk.wire(80, 340, 80, spine - 9, "line", width=STEM))
    body.append(tk.tag(170, 370, "itinerary: checkout.v3", colour=LINE))

    # --- the stops ----------------------------------------------------------
    stops = [
        (100, 1, "inventory", ["reserve-stock", "release-stock", "schema: stock"], True),
        (238, 2, "payment", ["authorise-payment", "void-authorisation", "schema: auths"], True),
        (376, 3, "loyalty", ["award-points", "revoke-points", "schema: points"], True),
        (514, 4, "notification", ["send-confirmation", "always: true", "schema: messages"], False),
    ]
    for x, number, name, rows, ring in stops:
        centre = x + 62
        body.append(tk.stop(centre, spine, number, ring=ring, radius=12))
        body.append(tk.service(x, 444, 124, 82, name, rows, size=11.5))
        body.append(tk.wire(centre, spine + (17 if ring else 12), centre, 440, "line",
                            width=STEM))

    # --- the two things MaltaShop does not run ------------------------------
    body.append(tk.service(207, 560, 186, 58, "Card acquirer", ["tokens only"], fill=PAPER))
    body.append(tk.service(483, 560, 186, 58, "E-mail provider", ["one HTTP call"], fill=PAPER))
    body.append(tk.wire(300, 530, 300, 556, "ink", pattern=SKETCH))
    body.append(tk.wire(576, 530, 576, 556, "ink", pattern=SKETCH))

    body.append(tk.key(44, 652, [
        (LINE, None, "the spine: every stop is delivered the same way"),
        (BACK, None, "a ringed stop owes an undo if a later stop refuses"),
    ]))
    body.append(tk.aside(470, 652, [
        "One Postgres cluster, one schema per service, and no",
        "service reads another's. Dashed: outside MaltaShop.",
    ]))
    tk.write("network", tk.svg(W, H, "\n".join(body)))


def slip():
    """Figure 3: what the slip is, and the three lists that make it work."""
    W, H = 880, 604
    body = [tk.head(W, NUMBERS["slip"], "The slip: three lists and a direction",
                    "The route travels on the message, so no service holds the plan.")]

    body.append(tk.card(44, 128, 392, 244, "the slip, in flight", [
        ("slip_id", "one journey"),
        ("order_id", "the business key"),
        ("correlation_id", "one id across every log"),
        ("itinerary", "checkout.v3 — which template"),
        ("direction", "FORWARD or UNWINDING"),
        ("remaining[]", "stops not yet made"),
        ("owed[]", "undos now due, newest first"),
        ("visited[]", "what each stop did, and when"),
        ("payload", "the basket, the customer, the total"),
        ("failure", "set only when a stop refused"),
    ], value_x=170, gap=19))

    body.append(tk.card(44, 400, 392, 148, "what a stop may do", [
        ("read", "the one stop addressed to it"),
        ("write", "its own schema, once, idempotently"),
        ("append", "one visit, and one debt if it owes one"),
        ("forward", "to whatever the slip names next"),
        ("never", "name another service, or a next step"),
    ], value_x=140, gap=19))

    # --- the two stacks, and the one move between them ----------------------
    body.append(tk.label(470, 152, "remaining", size=11.5, anchor="start", weight="600",
                         colour=LINE, caps=True))
    for i, row in enumerate(["payment", "loyalty", "notification"]):
        y = 166 + i * 30
        body.append(tk.clip(470, y, 150, 24, fill=WHITE, stroke=LINE, cut=6))
        body.append(tk.label(480, y + 16, row, size=9.5, anchor="start", colour=INK,
                             mono=True))
    body.append(tk.label(470, 272, "popped from the front", size=9, anchor="start",
                         colour=QUIET, italic=True))

    body.append(tk.label(670, 152, "owed", size=11.5, anchor="start", weight="600",
                         colour=BACK, caps=True))
    body.append(tk.clip(670, 166, 150, 24, fill=WHITE, stroke=BACK, cut=6))
    body.append(tk.label(680, 182, "release-stock", size=9.5, anchor="start", colour=INK,
                         mono=True))
    body.append(tk.label(670, 212, "pushed on the back,", size=9, anchor="start",
                         colour=QUIET, italic=True))
    body.append(tk.label(670, 225, "popped from the back", size=9, anchor="start",
                         colour=QUIET, italic=True))
    body.append(tk.wire(624, 178, 664, 178, "back", width=STEM))
    body.append(tk.label(644, 168, "undo", size=8.5, colour=BACK, mono=True))

    # --- what each stop wrote down ------------------------------------------
    body.append(tk.label(470, 312, "visited", size=11.5, anchor="start", weight="600",
                         colour=INK, caps=True))
    for i, (service, operation, outcome) in enumerate(
            [("inventory", "reserve-stock", "HELD 1 × SOF-2ST-LIN"),
             ("payment", "authorise-payment", "AUTHORISED 409.50 EUR")]):
        y = 326 + i * 48
        body.append(tk.clip(470, y, 350, 40, fill=WHITE, stroke=RULE, cut=6))
        body.append(tk.label(480, y + 17, f"{service} · {operation}", size=9.5,
                             anchor="start", colour=INK, mono=True))
        body.append(tk.label(480, y + 31, outcome, size=9, anchor="start", colour=QUIET,
                             mono=True))

    body.append(tk.aside(470, 446, [
        "An append-only record, and the reason the support desk can",
        "say what happened to one order in the order it happened.",
        "A stop cannot reorder the route; only the template that",
        "issued the slip can. The order of work is a document under",
        "version control, not control flow spread across six repositories.",
    ]))
    tk.write("slip", tk.svg(W, H, "\n".join(body)))


def journey():
    """Figure 4: the forward route, and the return route when a stop refuses."""
    W, H = 880, 748
    body = [tk.head(W, NUMBERS["journey"], "One checkout, two journeys",
                    "A refusal does not raise an alarm: it reverses the line and keeps going.")]

    def naming(x, y, name, operation):
        """Both labels go above the line, so no line ever crosses a word."""
        return "\n".join([
            tk.label(x, y - 46, name, size=11, colour=INK, weight="600"),
            tk.label(x, y - 30, operation, size=9, colour=QUIET, mono=True),
        ])

    # ---------------------------------------------------------- the happy route
    body.append(tk.label(44, 142, "the route when nothing refuses — checkout.v3", size=11,
                         anchor="start", colour=LINE, weight="600", caps=True))
    line = 218
    body.append(tk.track([(77, line), (812, line)]))
    body.append(tk.terminus(70, line, "basket"))
    for x, number, name, operation, ring in [(188, 1, "inventory", "reserve-stock", True),
                                             (348, 2, "payment", "authorise-payment", True),
                                             (508, 3, "loyalty", "award-points", True),
                                             (668, 4, "notification", "send-confirmation", False)]:
        body.append(tk.stop(x, line, number, ring=ring))
        body.append(naming(x, line, name, operation))
    body.append(tk.label(812, line - 46, "CONFIRMED", size=10, anchor="end", colour=INK,
                         weight="600", caps=True))

    body.append(tk.hair(44, 296, 836, 296, RULE, HAIR, SKETCH))

    # ------------------------------------------------- the same slip, declined
    body.append(tk.label(44, 332, "the same slip, when the card is declined", size=11,
                         anchor="start", colour=BACK, weight="600", caps=True))
    a, b, c = 402, 498, 594          # forward lane, unwinding lane, always lane

    # Every line first, so that a stop is never drawn over.
    body.append(tk.track([(77, a), (348, a)], head=False))
    body.append(tk.track([(348, a), (348, b), (188, b)], colour="back", head=False))
    body.append(tk.track([(188, b), (188, c), (812, c)], colour="back"))
    body.append(tk.terminus(70, a, "basket"))

    body.append(tk.stop(188, a, 1, ring=True))
    body.append(naming(188, a, "inventory", "reserve-stock"))
    body.append(tk.stop(348, a, 2, colour=BACK))
    body.append(naming(348, a, "payment", "refused: no funds"))
    body.append(tk.stop(188, b, 3, colour=BACK))
    body.append(naming(188, b, "inventory", "release-stock"))
    body.append(tk.stop(668, c, 4, colour=BACK))
    body.append(naming(668, c, "notification", "send-confirmation"))

    body.append(tk.tag(276, b - 16, "direction: UNWINDING", colour=BACK))
    body.append(tk.tag(420, c - 16, "always: true", colour=BACK))
    body.append(tk.label(812, c - 46, "CANCELLED", size=10, anchor="end", colour=BACK,
                         weight="600", caps=True))

    body.append(tk.aside(44, 654, [
        "Stop 4 is still made because its template entry says always. Without that flag the slip cleared its",
        "remaining stops on turning round: the order was cancelled correctly, the hold was released, and",
        "nobody told the customer. The defect and its fix are commit 9e02dcb in the repository.",
    ]))
    body.append(tk.key(44, 714, [
        (LINE, None, "forward: work being done"),
        (BACK, None, "unwinding: debts paid newest first, then the stops that happen either way"),
    ]))
    tk.write("journey", tk.svg(W, H, "\n".join(body)))


def pipeline():
    """Figure 6: one commit to production, drawn as the same kind of line."""
    W, H = 880, 584
    body = [tk.head(W, NUMBERS["pipeline"], "One commit to production in 14 minutes",
                    "The same idea as a checkout: numbered stops, and a gate that sends work back.")]

    line = 232
    body.append(tk.track([(77, line), (812, line)]))
    stops = [(170, 1, "build", "cargo build --release"),
             (280, 2, "test", "27 unit tests"),
             (390, 3, "image", "6 × 53.6 MB"),
             (500, 4, "smoke", "55 assertions"),
             (610, 5, "staging", "fly deploy"),
             (720, 6, "production", "canary 10%")]
    for x, number, name, detail in stops:
        body.append(tk.stop(x, line, number))
        body.append(tk.label(x, line - 46, name, size=11, colour=INK, weight="600"))
        body.append(tk.label(x, line - 30, detail, size=9, colour=QUIET, mono=True))
    body.append(tk.terminus(70, line, "git push"))
    body.append(tk.label(812, line - 46, "LIVE", size=10, anchor="end", colour=INK,
                         weight="600", caps=True))

    # The gate: anything that fails goes back to the person who pushed it.
    body.append(tk.track([(500, line + 13), (500, 318), (70, 318), (70, line + 9)],
                         colour="back"))
    body.append(tk.label(290, 338, "a failed assertion sends the commit back, and nothing is promoted",
                         size=9.5, colour=BACK, italic=True))

    body.append(tk.card(44, 390, 380, 142, "what each stop costs", [
        ("build + test", "4 min 10 s"),
        ("six images", "3 min 50 s"),
        ("smoke on staging", "2 min 30 s"),
        ("canary, then full", "3 min 30 s"),
        ("total, p50", "14 min"),
    ], value_x=230, gap=19))

    body.append(tk.card(456, 390, 380, 142, "what is promoted", [
        ("built", "once, on the commit"),
        ("tagged", "the commit sha"),
        ("staging", "the digest production gets"),
        ("rollback", "fly releases rollback, 40 s"),
        ("cadence", "weekly now, on demand later"),
    ], value_x=160, gap=19))
    tk.write("pipeline", tk.svg(W, H, "\n".join(body)))


def watch():
    """Figure 8: what is measured, and what an engineer does with it at 3 a.m."""
    W, H = 880, 558
    body = [tk.head(W, NUMBERS["watch"], "What is measured, and what is done about it",
                    "Every log line, span and event on a checkout carries the same correlation id.")]

    body.append(tk.card(44, 128, 380, 166, "the objectives", [
        ("availability", "99.9% of checkouts settle"),
        ("latency", "99% settle inside 20 s"),
        ("error budget", "43 min a month"),
        ("burn alert", "2% of budget in 1 h → page"),
        ("slow alert", "5% in 6 h → ticket"),
        ("review", "monthly, with the cost sheet"),
    ], value_x=170, gap=19))

    body.append(tk.card(456, 128, 380, 166, "where a number comes from", [
        ("slips settled", "order-service, done stream"),
        ("stops retried", "the worker loop, per service"),
        ("quarantined", "entries nothing could parse"),
        ("unwound", "slips whose direction turned"),
        ("stock drift", "holds against stock, hourly"),
        ("cost", "Fly.io machine-seconds, daily"),
    ], value_x=170, gap=19))

    body.append(tk.label(44, 342, "what the on-call engineer actually does", size=11,
                         anchor="start", colour=LINE, weight="600", caps=True))
    line = 416
    body.append(tk.track([(77, line), (812, line)]))
    for x, number, name, detail in [(190, 1, "page", "burn rate, not a single error"),
                                    (370, 2, "dashboard", "which stop is refusing"),
                                    (550, 3, "one id", "grep the correlation id"),
                                    (720, 4, "visited[]", "the order it happened in")]:
        body.append(tk.stop(x, line, number))
        body.append(tk.label(x, line - 46, name, size=11, colour=INK, weight="600"))
        body.append(tk.label(x, line - 30, detail, size=9, colour=QUIET, mono=True))
    body.append(tk.terminus(70, line, ""))

    body.append(tk.aside(44, 478, [
        "The slip is the trace. visited[] already holds the order of events for one checkout, so the first",
        "question on call — what happened to order 7f3a? — is answered by one GET rather than by joining",
        "six services' logs on a timestamp. Two operations staff can hold this rota.",
    ]))
    tk.write("watch", tk.svg(W, H, "\n".join(body)))


def prototype():
    """Figure 9: what one command starts, and what proves it works."""
    W, H = 880, 502
    body = [tk.head(W, NUMBERS["prototype"], "What docker compose up starts",
                    "Eight containers, six of them 53.6 MB, and 82 checks that have to pass.")]

    body.append(tk.service(44, 134, 180, 70, "order", ["localhost:9680", "issues slips"],
                           width=STEM))
    boxes = [(244, "inventory", "9681"), (404, "payment", "9682"),
             (564, "loyalty", "9683"), (704, "notification", "9684")]
    for x, name, port in boxes:
        w = 132 if x != 704 else 132
        body.append(tk.service(x, 134, w, 70, name, [f"localhost:{port}"]))

    body.append(tk.store(44, 244, 180, 56, "redis:7.4-alpine", ["localhost:6381"]))
    body.append(tk.store(244, 244, 292, 56, "postgres:17-alpine", ["localhost:5441 · 6 schemas"]))
    body.append(tk.service(564, 244, 272, 56, "feed", ["localhost:9685 · maltashop:events"]))

    body.append(tk.card(44, 334, 380, 140, "what is checked, and by what", [
        ("cargo test", "27 unit tests, no I/O"),
        ("scripts/smoke.sh", "55 assertions, live stack"),
        ("the switch", "v2 → v3 with no redeploy"),
        ("the refusal", "hold released, customer told"),
        ("idempotency", "the same key returns one order"),
    ], value_x=200, gap=19))

    body.append(tk.tally(456, 376, "53.6 MB", "per service image"))
    body.append(tk.tally(620, 376, "4.4 MB", "per binary"))
    body.append(tk.tally(456, 436, "27 + 55", "tests and assertions"))
    # Not a commit count: that would change every time this figure is drawn.
    body.append(tk.tally(620, 436, "0", "quarantined"))
    body.append(tk.aside(456, 476, [
        "distroless/cc runtime: no shell, no package",
        "manager, non-root. Nothing to upgrade but libc.",
    ]))
    tk.write("prototype", tk.svg(W, H, "\n".join(body)))


if __name__ == "__main__":
    for drawing in (network, slip, journey, pipeline, watch, prototype):
        drawing()
