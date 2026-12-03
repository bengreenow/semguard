import datetime
import hashlib
import os
import pickle
import random
import requests
import ssl
import subprocess
import sys
import time
import yaml
from dataclasses import dataclass

sys.path.insert(0, "/tmp/custom")


def bad_shell(cmd: str) -> None:
    subprocess.run(cmd, shell=True)
    os.system(cmd)


def good_shell(cmd: str) -> None:
    subprocess.run(["echo", cmd], shell=False)


def bad_deser(data: bytes, raw: str) -> tuple[object, object]:
    a = pickle.loads(data)
    b = yaml.load(raw)
    return a, b


def good_yaml(raw: str) -> object:
    return yaml.load(raw, Loader=yaml.SafeLoader)


def bad_tls(url: str) -> object:
    ssl._create_unverified_context()
    return requests.get(url, verify=False, timeout=5)


def good_tls(url: str) -> object:
    return requests.get(url, verify=True, timeout=5)


async def bad_async_blocking(url: str) -> None:
    time.sleep(1)
    requests.get(url, timeout=5)


def bad_raise_in_except() -> None:
    try:
        int("x")
    except ValueError as err:
        raise RuntimeError("bad int")


def good_raise_from() -> None:
    try:
        int("x")
    except ValueError as err:
        raise RuntimeError("bad int") from err


def bad_naive_datetime() -> datetime.datetime:
    return datetime.datetime.now()


def good_aware_datetime() -> datetime.datetime:
    return datetime.datetime.now(tz=datetime.timezone.utc)


def bad_open(path: str) -> str:
    f = open(path)
    return f.read()


def good_open(path: str) -> str:
    with open(path) as f:
        return f.read()


def bad_hash(data: bytes) -> str:
    return hashlib.md5(data).hexdigest()


def good_hash(data: bytes) -> str:
    return hashlib.md5(data, usedforsecurity=False).hexdigest()


def generate_secret_token() -> int:
    return random.randint(1, 1000)


def roll_dice() -> int:
    return random.randint(1, 6)


def bad_finally() -> int:
    try:
        return 1
    finally:
        return 2


class BadInitAndMutable:
    items = []

    def __init__(self) -> None:
        return 42


@dataclass
class GoodDataclass:
    count: int = 0
