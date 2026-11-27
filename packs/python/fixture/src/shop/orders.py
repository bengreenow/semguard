"""Orders."""

import abc
import pdb
from datetime import datetime
from typing import Any, Protocol

import requests

from .prices import *

COUNT = 0


class Store(Protocol):
    def save(self, order: "Order") -> None: ...


class Base(abc.ABC):
    @abc.abstractmethod
    def total(self) -> int:
        raise NotImplementedError


class Order(Base):
    def __init__(self, items=[]):
        self.items = items

    def total(self) -> int:
        return sum(self.items)

    def refund(self):
        pass

    def restock(self):
        # TODO: implement
        pass

    def close(self):
        """Nothing to close: an order holds no connection."""

    def ship(self):
        raise NotImplementedError("each kind of order ships its own way")

    def describe(self, extra: Any) -> str:
        return str(extra)


def place(order: Order) -> None:
    global COUNT
    assert order.items
    print("placing", order)
    try:
        requests.post("https://shop.example/orders", json=order.items)
    except:
        raise
    try:
        requests.get("https://shop.example/health", timeout=5)
    except Exception:
        pass
    try:
        order.refund()
    except KeyError:
        pass
    when = datetime.utcnow()
    value = eval("1 + 1")  # type: ignore
    other = len(order.items)  # type: ignore[arg-type]
    fine = len(order.items)  # noqa: E501
    blanket = len(order.items)  # noqa
    breakpoint()
    pdb.set_trace()
    COUNT += value + other + fine + blanket + when.second


def cancel(order: Order) -> None:
    raise NotImplementedError


def nested(order: Order) -> int:
    for item in order.items:
        if item:
            while item:
                with open("x") as f:
                    if f:
                        return 1
    return 0
