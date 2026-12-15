#!/usr/bin/env bash
# Waits for every service to answer /health/ready.
#
# The images hold one binary and no HTTP client, so the readiness check is made
# from outside the container — which is what Fly.io does in production too.
set -euo pipefail
PORTS="${PORTS:-9680 9681 9682 9683 9684 9685}"
DEADLINE=$(( $(date +%s) + ${TIMEOUT:-120} ))

for port in $PORTS; do
  until curl -fsS "http://localhost:${port}/health/ready" >/dev/null 2>&1; do
    if [ "$(date +%s)" -ge "$DEADLINE" ]; then
      echo "port ${port} never became ready" >&2
      exit 1
    fi
    sleep 1
  done
done
echo "all services ready"
