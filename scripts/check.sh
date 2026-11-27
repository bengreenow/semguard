#!/bin/sh
# Runs `anvil check --format github`, as setup-anvil does after installing it.
#
# `ANVIL_BASE` is the revision to check against (a pull request's base), or empty or
# `none` for a check of everything. A shallow checkout doesn't have it, so it's fetched,
# alone: `--base` reads only that commit's tree. `ANVIL_ARGS` are more arguments to
# `anvil check`.

set -eu

base="${ANVIL_BASE:-}"
[ "$base" = none ] && base=""

if [ -n "$base" ] && ! git cat-file -e "$base^{commit}" 2>/dev/null; then
  echo "Fetching the base, $base"
  git fetch --quiet --no-tags --depth=1 origin "$base" ||
    { echo "::error::couldn't fetch the base, $base, from origin"; exit 1; }
fi

set -- check --format github
[ -n "$base" ] && set -- "$@" --base "$base"
# shellcheck disable=SC2086 # ANVIL_ARGS is split into arguments, as a shell would
set -- "$@" ${ANVIL_ARGS:-}
echo "anvil $*"
anvil "$@"
