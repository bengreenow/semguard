#!/bin/sh
# Runs `semguard check --format github`, as setup-semguard does after installing it.
# `SEMGUARD_ARGS` are more arguments to `semguard check`. The project is set up as it builds:
# its dependencies installed by the steps before.

set -eu

set -- check --format github
# shellcheck disable=SC2086 # SEMGUARD_ARGS is split into arguments, as a shell would
set -- "$@" ${SEMGUARD_ARGS:-}
echo "semguard $*"
semguard "$@"
