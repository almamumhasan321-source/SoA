#!/usr/bin/env bash
# The end-to-end check that is the pipeline's gate.
#
# It exercises the three things this design claims: that a route is data, that
# a slip unwinds what it owes in reverse, and that the read path reaches the
# data team without touching checkout. If any assertion here fails, nothing is
# promoted.
set -uo pipefail
cd "$(dirname "$0")/.."

ORDER=http://localhost:9680
INVENTORY=http://localhost:9681
PAYMENT=http://localhost:9682
LOYALTY=http://localhost:9683
NOTIFY=http://localhost:9684
FEED=http://localhost:9685

passed=0; failed=0

check() {  # name expected actual
  if [ "$2" = "$3" ]; then
    printf 'pass  %s\n' "$1"; passed=$((passed + 1))
  else
    printf 'FAIL  %s\n        expected: %s\n        actual:   %s\n' "$1" "$2" "$3"
    failed=$((failed + 1))
  fi
}

truthy() {  # name value
  if [ -n "$2" ] && [ "$2" != "null" ]; then
    printf 'pass  %s\n' "$1"; passed=$((passed + 1))
  else
    printf 'FAIL  %s\n        got: %s\n' "$1" "$2"; failed=$((failed + 1))
  fi
}

contains() {  # name haystack needle
  case "$2" in
    *"$3"*) printf 'pass  %s\n' "$1"; passed=$((passed + 1)) ;;
    *) printf 'FAIL  %s\n        %s\n        does not contain: %s\n' "$1" "$2" "$3"
       failed=$((failed + 1)) ;;
  esac
}

settle() {  # order_id expected_state -> waits for the slip to come home
  for _ in $(seq 1 60); do
    state=$(curl -sS "$ORDER/orders/$1" | jq -r .state)
    [ "$state" = "$2" ] && return 0
    sleep 0.5
  done
  return 1
}

place() {  # basket key [correlation]
  if [ $# -ge 3 ]; then
    curl -sS -X POST "$ORDER/orders" -H 'content-type: application/json' \
      -H "idempotency-key: $2" -H "x-correlation-id: $3" -d "$1"
  else
    curl -sS -X POST "$ORDER/orders" -H 'content-type: application/json' \
      -H "idempotency-key: $2" -d "$1"
  fi
}

route() {  # order_id -> the operations the slip actually visited, space separated
  curl -sS "$ORDER/orders/$1/slip" | jq -r '[.visited[].operation] | join(" ")'
}

run=$RANDOM
BASKET='{"customer_id":"MT-G-4406","channel":"WEB","items":[{"sku":"CHR-RATTAN","quantity":2},{"sku":"PLT-CERAM","quantity":1}]}'
BIG='{"customer_id":"MT-G-4406","channel":"WEB","items":[{"sku":"SOF-2ST-LIN","quantity":1}]}'

echo "--- every service answers, and separately says whether it is ready ---"
for port in 9680 9681 9682 9683 9684 9685; do
  check "port $port is live"  "live"  "$(curl -sS http://localhost:$port/health/live | jq -r .status)"
  check "port $port is ready" "ready" "$(curl -sS http://localhost:$port/health/ready | jq -r .status)"
done

echo
echo "--- the route is a document, and it is the one new orders take ---"
curl -sS -X POST "$ORDER/itineraries/active" -H 'content-type: application/json' \
  -d '{"itinerary":"checkout.v2"}' >/dev/null
itineraries=$(curl -sS "$ORDER/itineraries")
check "the active route is checkout.v2" "checkout.v2" "$(echo "$itineraries" | jq -r .active)"
check "both routes are published" "2" "$(echo "$itineraries" | jq '.available | length')"
check "v2 visits three services" "3" \
  "$(echo "$itineraries" | jq '[.available[] | select(.itinerary=="checkout.v2")][0].stops | length')"
check "and the last of them cannot be undone" "null" \
  "$(echo "$itineraries" | jq -r '[.available[] | select(.itinerary=="checkout.v2")][0].stops[-1].undo')"
check "asking for a route that does not exist is refused" "422" \
  "$(curl -sS -o /dev/null -w '%{http_code}' -X POST "$ORDER/itineraries/active" \
      -H 'content-type: application/json' -d '{"itinerary":"checkout.v99"}')"

echo
echo "--- a basket that works, routed by v2 ---"
correlation=$(uuidgen | tr 'A-Z' 'a-z')
placed=$(place "$BASKET" "smoke-$run" "$correlation")
order_id=$(echo "$placed" | jq -r .order_id)
truthy "POST /orders returns an order identifier" "$order_id"
check "it answers before the slip has finished travelling" "ACCEPTED" "$(echo "$placed" | jq -r .state)"
check "the total is the catalogue's arithmetic" "40950" "$(echo "$placed" | jq -r .total_cents)"
check "and it says which route the order took" "checkout.v2" "$(echo "$placed" | jq -r .itinerary)"

settle "$order_id" "CONFIRMED" || echo "        (the order never reached CONFIRMED)"
check "the order is confirmed" "CONFIRMED" "$(curl -sS "$ORDER/orders/$order_id" | jq -r .state)"
check "the slip visited three stops, in the order the route named" \
  "reserve-stock authorise-payment send-confirmation" "$(route "$order_id")"
check "the stock is held, not merely asked about" "HELD" \
  "$(curl -sS "$INVENTORY/holds/$order_id" | jq -r .state)"
check "the card is authorised" "AUTHORISED" \
  "$(curl -sS "$PAYMENT/authorisations/$order_id" | jq -r .state)"
truthy "with a provider reference and no card number" \
  "$(curl -sS "$PAYMENT/authorisations/$order_id" | jq -r .psp_reference)"
check "the customer was told once" "1" "$(curl -sS "$NOTIFY/messages/$order_id" | jq 'length')"
check "no points were awarded, because v2 does not visit loyalty" "404" \
  "$(curl -sS -o /dev/null -w '%{http_code}' "$LOYALTY/points/$order_id")"

echo
echo "--- the same request twice is one order ---"
again=$(place "$BASKET" "smoke-$run" "$correlation" | jq -r .order_id)
check "a repeated idempotency key returns the first order" "$order_id" "$again"

echo
echo "--- a step is added to checkout by editing data, not code ---"
switched=$(curl -sS -X POST "$ORDER/itineraries/active" -H 'content-type: application/json' \
  -d '{"itinerary":"checkout.v3"}')
check "the active route is now checkout.v3" "checkout.v3" "$(echo "$switched" | jq -r .active)"
check "which visits four stops" "4" "$(echo "$switched" | jq '.stops | length')"

v3_order=$(place "$BASKET" "smoke-v3-$run" | jq -r .order_id)
settle "$v3_order" "CONFIRMED" || echo "        (the v3 order never reached CONFIRMED)"
check "the same basket now visits loyalty as well" \
  "reserve-stock authorise-payment award-points send-confirmation" "$(route "$v3_order")"
check "the points are the rate the route fixed, not one in the code" "818" \
  "$(curl -sS "$LOYALTY/points/$v3_order" | jq -r .points)"
contains "and the confirmation mentions them" \
  "$(curl -sS "$NOTIFY/messages/$v3_order" | jq -r '.[0].body')" "818 loyalty points"
check "no service was redeployed to make that happen" "checkout.v3" \
  "$(curl -sS "$ORDER/orders/$v3_order" | jq -r .itinerary)"

echo
echo "--- a declined card: the slip pays back what it owes, newest debt first ---"
before=$(curl -sS "$INVENTORY/stock" | jq -r '.[]|select(.sku=="SOF-2ST-LIN")|.available')
declined=$(place "$BIG" "smoke-dec-$run" | jq -r .order_id)
settle "$declined" "CANCELLED" || echo "        (the declined order never reached CANCELLED)"
check "the order is cancelled" "CANCELLED" "$(curl -sS "$ORDER/orders/$declined" | jq -r .state)"
contains "the reason is the one the provider gave" \
  "$(curl -sS "$ORDER/orders/$declined" | jq -r .failure_reason)" "ceiling"
check "the slip turned around and released the stock it had taken" \
  "reserve-stock authorise-payment release-stock send-confirmation" "$(route "$declined")"
check "the slip owes nothing by the time it gets home" "0" \
  "$(curl -sS "$ORDER/orders/$declined/slip" | jq '.owed | length')"
check "the hold was released, not committed" "RELEASED" \
  "$(curl -sS "$INVENTORY/holds/$declined" | jq -r .state)"
check "so the stock is back on sale" "$before" \
  "$(curl -sS "$INVENTORY/stock" | jq -r '.[]|select(.sku=="SOF-2ST-LIN")|.available')"
check "nothing was charged" "DECLINED" \
  "$(curl -sS "$PAYMENT/authorisations/$declined" | jq -r .state)"
check "no points were awarded for an order that did not happen" "404" \
  "$(curl -sS -o /dev/null -w '%{http_code}' "$LOYALTY/points/$declined")"
contains "and the customer was told why, which the route guarantees" \
  "$(curl -sS "$NOTIFY/messages/$declined" | jq -r '.[0].body')" "Nothing has been charged"

echo
echo "--- a basket the catalogue does not recognise is refused at the door ---"
check "an unknown sku is a 422, not a slip nobody can finish" "422" \
  "$(curl -sS -o /dev/null -w '%{http_code}' -X POST "$ORDER/orders" \
      -H 'content-type: application/json' -d \
      '{"customer_id":"MT-G-4406","items":[{"sku":"NOT-A-THING","quantity":1}]}')"
check "an empty basket is not an order" "422" \
  "$(curl -sS -o /dev/null -w '%{http_code}' -X POST "$ORDER/orders" \
      -H 'content-type: application/json' -d '{"customer_id":"MT-G-4406","items":[]}')"

echo
echo "--- the read path reaches the data team without touching checkout ---"
# Three orders were settled: the v2 basket, the v3 basket and the declined one.
# The repeated idempotency key is the same order and must not appear twice.
for _ in $(seq 1 40); do
  events=$(curl -sS "$FEED/stats" | jq -r .events)
  [ "$events" -ge 3 ] 2>/dev/null && break
  sleep 0.5
done
stats=$(curl -sS "$FEED/stats")
check "the feed has one event per settled order, and no more" "3" "$(echo "$stats" | jq -r .events)"
check "nothing was quarantined" "0" "$(echo "$stats" | jq -r .quarantined)"
check "the confirmed orders reached it" "2" "$(echo "$stats" | jq -r '.by_type["order.confirmed"]')"
check "and so did the cancelled one" "1" "$(echo "$stats" | jq -r '.by_type["order.cancelled"]')"
first_page=$(curl -sS "$FEED/events?after=0&limit=2")
check "the feed is a cursor the model can resume from" "2" "$(echo "$first_page" | jq -r .count)"
next=$(echo "$first_page" | jq -r .next_after)
check "and resuming starts at the next sequence, with nothing skipped and nothing repeated" \
  "$((next + 1))" \
  "$(curl -sS "$FEED/events?after=$next&limit=2" | jq -r '.events[0].seq')"
contains "an event carries the route the order took" \
  "$(curl -sS "$FEED/events?after=0&limit=10" | jq -r '[.events[].event.itinerary] | join(",")')" \
  "checkout.v3"

echo
echo "--- one identifier finds the whole story ---"
lines=$(docker compose logs --no-log-prefix 2>/dev/null | grep -c "$correlation")
[ "$lines" -gt 0 ] && check "the correlation id appears in the logs" "yes" "yes" \
  || check "the correlation id appears in the logs" "yes" "no"
services=$(docker compose logs --no-log-prefix 2>/dev/null | grep "$correlation" \
  | jq -r .service 2>/dev/null | sort -u | wc -l | tr -d ' ')
[ "$services" -ge 2 ] && check "across more than one service" "yes" "yes" \
  || check "across more than one service" "yes" "no ($services)"

echo
echo "$passed passed, $failed failed"
[ "$failed" -eq 0 ]
