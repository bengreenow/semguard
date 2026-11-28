# Copyright 2026 Shop Inc.
# Licensed under the MIT license.

# ==========
# TODO: fix later
# This used to call the old API, now it uses the new one.
# total = compute(order)
# See https://github.com/shop/shop/pull/12
# Kept for backwards compatibility with legacy callers.
# Shipping 🚚

# Helpers

# The total of an order, in cents: tax is added at checkout, and the
# start of the next order resets it.

# We leverage a robust pipeline.
# Fast — and cheap.


def legacy_total(order):
    """Totals an order."""
    result = 0
    # Get the total
    result = get_total(order)
    return result


def get_total(order):
    return 0
