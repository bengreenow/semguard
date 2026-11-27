#!/bin/sh
# Runs `anvil check --format github`, as setup-anvil does after installing it.
# `ANVIL_ARGS` are more arguments to `anvil check`. The project is set up as it builds:
# its dependencies installed by the steps before.

set -eu

set -- check --format github
# shellcheck disable=SC2086 # ANVIL_ARGS is split into arguments, as a shell would
set -- "$@" ${ANVIL_ARGS:-}
echo "anvil $*"
anvil "$@"
