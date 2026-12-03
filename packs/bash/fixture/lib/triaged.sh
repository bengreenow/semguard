#!/bin/bash
# shellcheck disable=SC2162,SC2155
set -e

ask() {
  local answer=$(cat)
  read reply
  echo "$answer $reply"
}
