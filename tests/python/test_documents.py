"""Runs the Python examples of the README and the user guide.

An example is a statement followed by its value in a comment, either
after the statement or on the next line, as in `# 'x^2'`. The comment may
continue after the value with `: an explanation`. Every such statement
must give that value, so that the documents stay true to the engine.
"""

import ast
import re
from pathlib import Path

import mathconv
import pytest

ROOT = Path(__file__).resolve().parents[2]
GUIDE = sorted((ROOT / "docs" / "guide").glob("*.md"))
DOCUMENTS = ["README.md", *(path.relative_to(ROOT).as_posix() for path in GUIDE)]
FENCE = re.compile(r"^```python\n(.*?)^```", re.MULTILINE | re.DOTALL)


def expected_value(comment):
    """The Python value that opens a comment, or raises ValueError."""
    text = comment.lstrip("#").strip()
    parts = text.split(": ")
    for end in range(1, len(parts) + 1):
        try:
            return ast.literal_eval(": ".join(parts[:end]))
        except (ValueError, SyntaxError):
            continue
    raise ValueError(comment)


def comment_for(statement, lines):
    """The comment that states what an expression statement gives."""
    line = lines[statement.end_lineno - 1]
    after = line[statement.end_col_offset :].strip()
    if after.startswith("#"):
        return after
    following = lines[statement.end_lineno].strip() if statement.end_lineno < len(lines) else ""
    return following if following.startswith("#") else None


def blocks():
    """Each Python block of the documents as (name, source)."""
    found = []
    for name in DOCUMENTS:
        text = (ROOT / name).read_text(encoding="utf-8")
        for number, block in enumerate(FENCE.findall(text), start=1):
            found.append((f"{name}-{number}", block))
    return found


def run(block):
    """Runs a block and returns how many values it checked."""
    try:
        module = ast.parse(block)
    except SyntaxError:
        return 0  # a signature listing, not code
    lines = block.splitlines()
    scope = {"mathconv": mathconv}  # the documents import it once, in the first example
    checked = 0
    for statement in module.body:
        code = ast.Module([statement], type_ignores=[])
        if isinstance(statement, ast.Expr) and (comment := comment_for(statement, lines)):
            value = eval(compile(ast.Expression(statement.value), "<example>", "eval"), scope)
            assert value == expected_value(comment), ast.unparse(statement)
            checked += 1
        else:
            exec(compile(code, "<example>", "exec"), scope)
    return checked


@pytest.mark.parametrize(("name", "block"), blocks(), ids=[name for name, _ in blocks()])
def test_documented_examples_give_their_values(name, block):
    run(block)


def test_the_documents_hold_examples_with_values():
    assert sum(run(block) for _, block in blocks()) >= 4
