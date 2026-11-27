from shop.orders import Order


def test_total():
    order = Order([1, 2])
    print(order)
    assert order.total() == 3
    try:
        order.refund()
    except Exception:
        raise


def test_later():
    pass
