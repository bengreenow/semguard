import pytest


@pytest.mark.skip
def test_skipped_no_reason() -> None:
    pass


@pytest.mark.skip(reason="waiting on upstream")
def test_skipped_with_reason() -> None:
    pass


def test_broad_raises() -> None:
    with pytest.raises(Exception):
        raise ValueError("x")


def test_specific_raises() -> None:
    with pytest.raises(ValueError):
        raise ValueError("x")
