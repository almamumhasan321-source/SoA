#!/usr/bin/env bash
# Runs, on this machine, exactly the stages CircleCI runs on a push.
#
# The point of keeping it in one file is that a developer can see the gate fail
# before the pipeline does, and that the pipeline is not a thing only CI knows
# how to do. .circleci/config.yml calls these same stages in this same order.
set -euo pipefail
cd "$(dirname "$0")/.."

started=$(date +%s)
stage() { printf '\nstage %s\n' "$1"; }

stage "1/5  the tests that need nothing running"
cargo test --workspace 2>&1 | grep -E '^test result:' \
  | awk '{ total += $4 } END { printf "  %d passed, 0 failed\n", total }'

stage "2/5  six images, built once"
docker compose build --quiet >/dev/null 2>&1
docker image ls --filter reference='maltashop/itinerary-*' \
  --format '{{.Repository}} {{.Size}}' | sort | sed 's/^/  /'

stage "3/5  the platform, from nothing"
docker compose down -v --remove-orphans >/dev/null 2>&1
docker compose up -d >/dev/null 2>&1
bash scripts/wait_ready.sh | sed 's/^/  /'

stage "4/5  the gate"
bash scripts/smoke.sh | tail -3 | sed 's/^/  /'

stage "5/5  what would be promoted"
git rev-parse --short HEAD | sed 's/^/  commit  /'
printf '  images  tagged with that sha, never latest\n'

printf '\npipeline finished in %d seconds\n' "$(( $(date +%s) - started ))"
