"""Throughput of the installed package on the benchmark set.

`cargo xtask throughput` runs this script with the interpreter of an
environment that holds the built wheel:

    python bench/python/throughput.py <runs> <formulas-directory>

For each file of the benchmark set, each target and each of the calls
`mathconv.convert`, one formula per call, and `Converter.convert_batch`,
the whole file in one call, it prints one line of JSON with the number of
formulas and the time of one pass over the file in each run. The files
of the directory hold MathML, and those of each subdirectory the source
format it is named after, such as `latex/typical.txt`. Like the
Rust driver, a run times the pass nine times, each time repeating it for
at least 10 ms, and keeps the best; one pass before the runs warms up
the converter.
"""

import json
import sys
import time
from collections.abc import Callable
from functools import partial
from pathlib import Path

import mathconv

TARGETS = ["latex", "text", "mathml"]
# Timed repetitions per run, of which the best counts.
REPETITIONS = 9
# A repetition lasts at least this long, in seconds.
REPETITION_TIME = 0.01


def seconds_per_pass(convert_file: Callable[[], object]) -> float:
    """The best time of one call of `convert_file` in one run."""
    best = float("inf")
    for _ in range(REPETITIONS):
        passes = 0
        start = time.perf_counter()
        elapsed = 0.0
        while elapsed < REPETITION_TIME:
            convert_file()
            passes += 1
            elapsed = time.perf_counter() - start
        best = min(best, elapsed / passes)
    return best


def convert_each(formulas: list[str], source: str, target: str) -> None:
    """Converts the formulas one call at a time."""
    for formula in formulas:
        mathconv.convert(formula, source, target)


def formula_files(directory: Path) -> list[tuple[str, str, Path]]:
    """The files of the benchmark set: the name a report gives each, its
    source format and its path."""
    files = [(path.name, "mathml", path) for path in sorted(directory.glob("*.txt"))]
    for folder in sorted(path for path in directory.iterdir() if path.is_dir()):
        files.extend(
            (f"{folder.name}/{path.name}", folder.name, path)
            for path in sorted(folder.glob("*.txt"))
        )
    return files


def main() -> None:
    runs = int(sys.argv[1])
    directory = Path(sys.argv[2])
    for name, source, path in formula_files(directory):
        formulas = path.read_text(encoding="utf-8").splitlines()
        for target in TARGETS:
            converter = mathconv.Converter(source, target)
            calls: list[tuple[str, Callable[[], object]]] = [
                ("convert", partial(convert_each, formulas, source, target)),
                ("convert_batch", partial(converter.convert_batch, formulas)),
            ]
            for call, convert_file in calls:
                convert_file()
                seconds = [seconds_per_pass(convert_file) for _ in range(runs)]
                line = {
                    "call": call,
                    "file": name,
                    "pair": f"{source}-{target}",
                    "formulas": len(formulas),
                    "seconds": seconds,
                }
                print(json.dumps(line), flush=True)


if __name__ == "__main__":
    main()
