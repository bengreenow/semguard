#!/bin/sh
set -eu
: > "$TAP/$$.started"
if [ "$1" = hook ]; then cat > "$TAP/$$.json"; exec < "$TAP/$$.json"; fi
if [ -e "$TAP/calls" ]; then phase=stop; else phase=start; fi
printf '%s\n' "$$" >> "$TAP/calls"
case "$FAULT:$phase" in
  held-pipe:stop)
    # The real checker exits; a helper keeps its output pipes open.
    if [ ! -e "$TAP/helper.pid" ]; then
      /usr/bin/python3 "$TAP/hang.py" &
      echo $! > "$TAP/helper.pid"
    fi;;
  hung-start:start|hung-stop:stop) exec /usr/bin/python3 "$TAP/hang.py";;
  missing:*|lost-at-stop:stop) exec "$TAP/nonexistent-semguard" "$@";;
esac
exec "$CANDIDATE" "$@"
