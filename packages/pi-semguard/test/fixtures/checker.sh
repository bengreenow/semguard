#!/bin/sh
# Run the scenario in the disposable check root. Avoid timing macOS's inspection
# of a newly created executable on every automatic-budget test.
exec /bin/sh ./scenario
