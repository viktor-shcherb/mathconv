from collections.abc import Iterable
from typing import Any, Self, final

__all__ = ["Converter", "Fallback", "Result", "convert"]

def convert(text: str, source: str = "mathml", target: str = "latex", **options: Any) -> str:
    """Convert one formula to a string."""

@final
class Fallback:
    """One thing a conversion could not convert."""

    @property
    def code(self) -> str:
        """What the fallback did, such as ``"unknown-element"``."""

    @property
    def detail(self) -> str:
        """The element, entity, character or notation concerned."""

@final
class Result:
    """The result of one conversion."""

    @property
    def output(self) -> str:
        """The formula in the target format."""

    @property
    def display(self) -> bool:
        """Whether the formula is a display formula."""

    @property
    def taken_from(self) -> str:
        """Where the output came from: ``"markup"``, ``"annotation"`` or ``"alttext"``."""

    @property
    def fallbacks(self) -> list[Fallback]:
        """Every fallback, in input order."""

@final
class Converter:
    """Converts formulas from a source format to a target format.

    A converter cannot be changed after it is made, so threads may share it.
    """

    def __new__(cls, source: str = "mathml", target: str = "latex", **options: Any) -> Self: ...
    def convert(self, text: str) -> str:
        """Convert one formula to a string."""

    def result(self, text: str) -> Result:
        """Convert one formula to a `Result`."""

    def convert_batch(self, texts: Iterable[str]) -> list[str]:
        """Convert formulas to strings, in input order."""

    def result_batch(self, texts: Iterable[str]) -> list[Result]:
        """Convert formulas to `Result` objects, in input order."""
