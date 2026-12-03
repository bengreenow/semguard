#!/usr/bin/env bash
set -euo pipefail

test_wait() {
  sleep 1
}
wait_ready() {
  while ! test -f ready; do
    sleep 1
  done
}
