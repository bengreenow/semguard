#!/usr/bin/env zsh
test_wait() {
  sleep 1
}
wait_ready() {
  while [[ ! -f ready ]]; do
    sleep 1
  done
}
