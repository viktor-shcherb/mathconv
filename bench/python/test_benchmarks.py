"""Benchmarks of the installed package, measured by pytest-codspeed.

They time what a Python user calls, including the call overhead and the
creation of the returned objects. The formulas of the batches come from
the benchmark set in `bench/formulas`.

    pytest bench/python --codspeed
"""

from pathlib import Path

import mathconv
import pytest

FORMULAS = Path(__file__).resolve().parent.parent / "formulas"

ONE_TOKEN = "<math><mi>x</mi></math>"
TYPICAL = "<math><msup><mi>x</mi><mn>2</mn></msup><mo>+</mo><mn>1</mn></math>"

BATCH_SIZES = {"10": 10, "400": 400}
TARGETS = ["latex", "text", "mathml"]


def _batch(size: int) -> list[str]:
    lines = (FORMULAS / "scripts.txt").read_text(encoding="utf-8").splitlines()
    return lines[:size]


@pytest.fixture(scope="module", params=TARGETS)
def converter(request: pytest.FixtureRequest) -> mathconv.Converter:
    return mathconv.Converter("mathml", request.param)


@pytest.fixture(params=BATCH_SIZES)
def batch(request: pytest.FixtureRequest) -> list[str]:
    return _batch(BATCH_SIZES[request.param])


@pytest.mark.parametrize("target", TARGETS)
@pytest.mark.parametrize("text", [ONE_TOKEN, TYPICAL], ids=["one-token", "typical"])
def test_convert(benchmark, text: str, target: str) -> None:
    benchmark(mathconv.convert, text, "mathml", target)


def test_convert_batch(benchmark, converter: mathconv.Converter, batch: list[str]) -> None:
    benchmark(converter.convert_batch, batch)


def test_result_batch(benchmark, converter: mathconv.Converter, batch: list[str]) -> None:
    benchmark(converter.result_batch, batch)
