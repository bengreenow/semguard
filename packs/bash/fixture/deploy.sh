#!/usr/bin/env bash
set -euo pipefail

# Previously, this used curl directly.
deploy() {
  local out
  out=`date +%s`
  eval "$1"
  cd /tmp
  cd /var || exit 1
  sudo rm -rf /tmp/staging
  echo "$out"
  echo "deployed at $(date +%s) by $(whoami)"
}

deep() {
  if [ "$1" = "a" ]; then
    for x in 1 2; do
      if [ "$x" = "1" ]; then
        while false; do
          if [ "$2" = "b" ]; then
            echo "deep"
          fi
        done
      fi
    done
  fi
}

clean() {
  local now
  now=$(date +%s)
  if cd /tmp; then
    echo "$now"
  fi
}
