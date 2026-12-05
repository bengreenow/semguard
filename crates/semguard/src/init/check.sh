# No automatic checks in branches or worktrees where this project hasn't opted in.
if [ ! -f "$project/semguard.toml" ] && [ ! -d "$project/.semguard/rules" ]; then
    exit 0
fi
if ! command -v semguard >/dev/null 2>&1; then
    echo 'semguard: Git hook skipped (semguard is not on PATH).' >&2
    exit 0
fi
exec semguard --root "$project" check --no-server </dev/null >&2
