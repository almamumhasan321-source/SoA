#!/usr/bin/env python3
"""Runs the demonstration behind Sections 2 and 6 and saves the evidence.

    python3 evidence/capture.py

Every screenshot renders the real output of the command printed above it, and
the same text is kept in evidence/transcripts/, so a reader who would rather
read than squint at an image can. Needs Docker, curl, jq, uuidgen and
Playwright.

The fourth capture is the one the argument rests on: the active route is
changed from checkout.v2 to checkout.v3 while the platform is running, and the
same basket then visits a service it did not visit a moment earlier. No image
is rebuilt and no process is restarted between the two halves of that shot.
"""
import html
import json
import re
import subprocess
import time
import uuid
from pathlib import Path

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
TRANSCRIPTS = ROOT / "evidence" / "transcripts"
SHOTS = ROOT / "evidence" / "screenshots"

ORDER = "http://localhost:9680"
INVENTORY = "http://localhost:9681"
PAYMENT = "http://localhost:9682"
LOYALTY = "http://localhost:9683"
NOTIFY = "http://localhost:9684"
FEED = "http://localhost:9685"

# Two rattan chairs and a planter: 2 x 18750 + 3450 = 40950 cents.
BASKET = ('{"customer_id":"MT-G-4406","channel":"WEB","items":['
          '{"sku":"CHR-RATTAN","quantity":2},{"sku":"PLT-CERAM","quantity":1}]}')
# A two-seat sofa at 112000 cents is over the 95000 ceiling, so the card is declined.
BIG = ('{"customer_id":"MT-G-4406","channel":"WEB","items":['
       '{"sku":"SOF-2ST-LIN","quantity":1}]}')

# A worker's console, in the same ink and tangerine the figures are drawn in, so
# that evidence and diagram read as one set. Teal marks the thing worth looking
# at, exactly as it marks the return journey in the figures. Nothing is red.
CONSOLE = """<!doctype html><html><head><meta charset="utf-8"><style>
 body {{ margin:0; padding:20px; background:#ffffff; }}
 .shell {{ width:{width}px; background:#232021; border:1px solid #232021; }}
 .rail {{ height:30px; background:#2e2a28; display:flex; align-items:center; padding:0 14px; }}
 .mark {{ width:9px; height:9px; background:#c8551b; margin-right:12px; flex:none; }}
 .what {{ color:#b2a89f; font:11px/1 Futura, 'Century Gothic', sans-serif; letter-spacing:1.5px;
          text-transform:uppercase; }}
 pre {{ margin:0; padding:15px 18px 18px; color:#e8e1d8;
        font:13px/1.55 'Andale Mono', Menlo, monospace; white-space:pre-wrap;
        word-break:break-all; }}
 .cmd {{ color:#e07b42; font-weight:700; }}
 .hl {{ color:#5cb6bb; font-weight:700; }}
 .ok {{ color:#9bb87d; }}
</style></head><body><div class="shell"><div class="rail">
 <span class="mark"></span><span class="what">{title}</span></div>
 <pre>{body}</pre></div></body></html>"""

ANSI = re.compile(r"\x1b\[[0-9;]*m")


def sh(command, check=True):
    """Runs a command and returns its output with colour codes stripped, so the
    transcript is plain text and the screenshot does its own highlighting."""
    result = subprocess.run(["bash", "-c", command], cwd=ROOT, text=True,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    if check and result.returncode != 0:
        raise SystemExit(f"command failed: {command}\n{result.stdout}")
    return ANSI.sub("", result.stdout).rstrip("\n")


class Console:
    def __init__(self, browser):
        self.browser = browser

    def capture(self, name, title, commands, highlight=None, width=1020):
        rows = []
        for command in commands:
            rows.append(f"$ {command}")
            output = sh(command, check=False)
            if output:
                rows.append(output)
            rows.append("")
        text = "\n".join(rows).rstrip("\n")
        (TRANSCRIPTS / f"{name}.txt").write_text(text + "\n", encoding="utf-8")

        lines = []
        for row in text.splitlines():
            if row.startswith("$ "):
                lines.append(f'<span class="cmd">{html.escape(row)}</span>')
            elif row.strip().startswith(("pass", "ok ", "stage ")):
                lines.append(f'<span class="ok">{html.escape(row)}</span>')
            else:
                lines.append(html.escape(row))
        body = "\n".join(lines)
        for mark in ([highlight] if isinstance(highlight, str) else (highlight or [])):
            body = body.replace(html.escape(mark), f'<span class="hl">{html.escape(mark)}</span>')

        page = self.browser.new_page(device_scale_factor=2,
                                     viewport={"width": width + 44, "height": 400})
        page.set_content(CONSOLE.format(width=width, title=html.escape(title), body=body))
        page.locator(".shell").screenshot(path=str(SHOTS / f"{name}.png"))
        page.close()
        print(f"  saved {name}")
        return text


def settle(order_id, state, tries=120):
    for _ in range(tries):
        if sh(f"curl -sS {ORDER}/orders/{order_id} | jq -r .state", check=False) == state:
            return
        time.sleep(0.5)
    raise SystemExit(f"{order_id} never reached {state}")


def place(basket, key, correlation=None):
    headers = f"-H 'idempotency-key: {key}' "
    if correlation:
        headers += f"-H 'x-correlation-id: {correlation}' "
    return json.loads(sh(f"curl -sS -X POST {ORDER}/orders -H 'content-type: application/json' "
                         f"{headers}-d '{basket}'"))


def choose(itinerary):
    sh(f"""curl -sS -X POST {ORDER}/itineraries/active -H 'content-type: application/json' """
       f"""-d '{{"itinerary":"{itinerary}"}}' >/dev/null""")


def main():
    TRANSCRIPTS.mkdir(parents=True, exist_ok=True)
    SHOTS.mkdir(parents=True, exist_ok=True)
    print("starting a fresh platform ...")
    sh("docker compose down -v --remove-orphans", check=False)
    sh("docker compose up -d --build", check=False)
    sh("bash scripts/wait_ready.sh")
    choose("checkout.v2")

    run = uuid.uuid4().hex[:6]
    correlation = str(uuid.uuid4())

    with sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        term = Console(browser)

        # Figure 10, Section 6.1: what one command actually starts.
        term.capture("01_compose_up", "eight containers, six of them 53.6 MB", [
            "docker compose ps --format 'table {{.Service}}\\t{{.Status}}' | cut -c1-86",
            "docker image ls --filter reference='maltashop/itinerary-*' "
            "--format '{{.Repository}} {{.Size}}' | sort"],
            width=900)

        # Figure 4, Section 2.2: the route, before anything is routed by it.
        # Contract-free choreography would leave this question unanswerable;
        # here the plan is a document that can simply be printed.
        term.capture("02_itinerary", "the route is a document, not control flow", [
            f"curl -sS {ORDER}/itineraries | jq '{{active, available: "
            "[.available[] | {itinerary, stops: [.stops[].operation]}]}'"],
            highlight=["\"checkout.v2\"", "\"award-points\""], width=1000)

        # Section 6.2: one checkout under the route that is active.
        order = place(BASKET, f"shot-{run}", correlation)
        order_id = order["order_id"]
        settle(order_id, "CONFIRMED")
        term.capture("03_checkout", "one checkout, routed by checkout.v2", [
            f"curl -sS {ORDER}/orders/{order_id} | jq '{{order_id, state, itinerary, total_cents}}'",
            f"curl -sS {ORDER}/orders/{order_id}/slip | jq -r '.visited[] "
            "| \"\\(.service)  \\(.operation)  \\(.outcome)\"'",
            f"curl -sS {LOYALTY}/points/{order_id} -o /dev/null -w 'loyalty says %{{http_code}}\\n'"],
            highlight=["\"CONFIRMED\"", "loyalty says 404"], width=1000)

        # Figure 5, Sections 2.2 and 5.2: the claim the whole version rests on.
        # A step is added to checkout while the platform is running, and the
        # same basket takes a different route.
        choose("checkout.v3")
        v3 = place(BASKET, f"shot-v3-{run}")["order_id"]
        settle(v3, "CONFIRMED")
        term.capture("04_switch", "a step added to checkout without a deployment", [
            """curl -sS -X POST http://localhost:9680/itineraries/active """
            """-H 'content-type: application/json' -d '{"itinerary":"checkout.v3"}' """
            "| jq '{active, stops}'",
            f"curl -sS {ORDER}/orders/{v3}/slip | jq -r '[.visited[].operation] | join(\"  →  \")'",
            f"curl -sS {ORDER}/orders/{v3}/slip | jq '[.visited[] "
            "| select(.operation==\"award-points\") | .detail][0]'",
            f"curl -sS {NOTIFY}/messages/{v3} | jq -r '.[0].body' | fold -s -w 86",
            # Uptime, not status: the point is that the two services this order
            # reached have been running since before the order existed.
            "docker inspect maltashop-itinerary-loyalty-service-1 "
            "maltashop-itinerary-notification-service-1 "
            "--format '{{.Name}} started {{.State.StartedAt}} restarts {{.RestartCount}}'",
            f"curl -sS {ORDER}/orders/{v3} | jq -r '\"this order placed \\(.created_at)\"'"],
            highlight=["award-points", "818", "818 loyalty points", "restarts 0"], width=1080)

        # Figure 11, Section 2.3: the return journey, and the stop that is made
        # either way.
        before = sh(f"curl -sS {INVENTORY}/stock | jq -r "
                    "'.[]|select(.sku==\"SOF-2ST-LIN\")|.available'")
        declined = place(BIG, f"shot-dec-{run}")["order_id"]
        settle(declined, "CANCELLED")
        term.capture("05_unwind", "a declined card: the slip pays back what it owes", [
            f"curl -sS {ORDER}/orders/{declined} | jq '{{state, failure_reason}}'",
            f"curl -sS {ORDER}/orders/{declined}/slip | jq -r '[.visited[].operation] "
            "| join(\"  →  \")'",
            f"curl -sS {ORDER}/orders/{declined}/slip | jq '{{direction, owed: (.owed|length)}}'",
            f"curl -sS {INVENTORY}/holds/{declined} | jq '{{state}}'",
            f"curl -sS {INVENTORY}/stock | jq -r '.[]|select(.sku==\"SOF-2ST-LIN\")"
            f"|\"available now \\(.available), before this order {before}\"'",
            f"curl -sS {NOTIFY}/messages/{declined} | jq -r '.[0].body' | fold -s -w 86"],
            highlight=["release-stock", "\"RELEASED\"", "Nothing has been charged"],
            width=1060)

        # Section 2.3: the business key, not a framework, is what makes a
        # repeated checkout safe.
        repeat = place(BASKET, f"shot-{run}", correlation)["order_id"]
        term.capture("06_idempotent", "the same basket sent twice is one order", [
            f"echo 'first  POST with idempotency-key: shot-{run}  ->  {order_id}'",
            f"echo 'second POST with idempotency-key: shot-{run}  ->  {repeat}'",
            f"curl -sS {ORDER}/orders?limit=50 | jq '[.orders[] "
            f"| select(.order_id==\"{order_id}\")] | length'"],
            highlight=[order_id], width=960)

        # Figure 12, Section 2.4: the read path the recommendation model uses.
        for _ in range(40):
            if int(sh(f"curl -sS {FEED}/stats | jq -r .events", check=False) or 0) >= 3:
                break
            time.sleep(0.5)
        term.capture("07_feed", "the read path, and the cursor it is read with", [
            f"curl -sS {FEED}/stats | jq '{{events, quarantined, by_type}}'",
            f"curl -sS '{FEED}/events?after=0&limit=2' | jq '{{count, next_after, "
            "events: [.events[] | {seq, event_type, itinerary: .event.itinerary}]}'",
            f"curl -sS '{FEED}/events?after=2&limit=2' | jq -r "
            + r''''.events[] | "seq \(.seq)  \(.event_type)  \(.event.itinerary)  '''
            + r'''route: \(.event.data.route | join(" "))"' '''],
            highlight=["\"quarantined\": 0", "checkout.v3"], width=1020)

        # Figure 13, Section 4.2: one identifier, six services.
        # Sorted by time rather than by container, because the question being
        # answered is "what happened to this order, in what order".
        term.capture("08_correlation", "one identifier finds the whole story", [
            f"docker compose logs --no-log-prefix | grep {correlation} | jq -s -r "
            + r''''sort_by(.time)[] | "\(.time[11:23])  \(.service)  \(.event)"' '''
            + "| head -12",
            f"docker compose logs --no-log-prefix | grep {correlation} "
            "| jq -r .service | sort -u | tr '\\n' ' '"],
            highlight=[correlation], width=1020)

        # Figure 14, Section 3.3: the gate, run exactly as the pipeline runs it.
        term.capture("09_pipeline", "the gate every change passes", [
            "bash scripts/run_pipeline.sh"],
            highlight=["55 passed, 0 failed", "27 passed"], width=1000)

        browser.close()
    print("evidence captured")


if __name__ == "__main__":
    main()
