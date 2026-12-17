"""Tests of the documented Python API of an installed mathconv package."""

import threading
import time

import mathconv
import pytest

SUM = "<math><mi>x</mi><mo>+</mo><mn>2</mn></math>"
LESS_OR_EQUAL = "<math><mi>α</mi><mo>&#x2264;</mo><mi>β</mi></math>"
DISPLAY_SUM = '<math display="block"><mi>x</mi><mo>+</mo><mn>2</mn></math>'
ANNOTATED = (
    '<math alttext="z"><semantics><mi>x</mi>'
    '<annotation encoding="application/x-tex">x^2</annotation></semantics></math>'
)
ALTTEXT_ONLY = '<math alttext=" $y$ "><mi>x</mi></math>'
NUMBERED = (
    '<math display="block"><mtable><mlabeledtr><mtd><mtext>(1)</mtext></mtd>'
    "<mtd><mi>x</mi></mtd></mlabeledtr></mtable></math>"
)


# convert


def test_convert_defaults_to_mathml_and_latex():
    assert mathconv.convert(SUM) == "x + 2"


def test_convert_names_formats_by_keyword_or_position():
    assert mathconv.convert(LESS_OR_EQUAL, target="text") == "α ≤ β"
    assert mathconv.convert(LESS_OR_EQUAL, "mathml", "text") == "α ≤ β"
    assert (
        mathconv.convert(LESS_OR_EQUAL, source="mathml", target="latex") == "\\alpha \\leq \\beta"
    )


def test_convert_returns_str():
    assert type(mathconv.convert(SUM)) is str


def test_convert_passes_options():
    assert mathconv.convert(SUM, delimiters="dollar") == "$x + 2$"
    assert mathconv.convert(ANNOTATED, prefer_carried_tex=True) == "x^2"


def test_convert_raises_for_bad_configuration():
    with pytest.raises(ValueError):
        mathconv.convert(SUM, target="html")


# options


@pytest.mark.parametrize(
    ("delimiters", "inline", "display"),
    [
        ("none", "a", "b"),
        ("dollar", "$a$", "$$b$$"),
        ("paren", "\\(a\\)", "\\[b\\]"),
    ],
)
def test_delimiters(delimiters, inline, display):
    converter = mathconv.Converter(delimiters=delimiters)
    assert converter.convert("<math><mi>a</mi></math>") == inline
    assert converter.convert('<math display="block"><mi>b</mi></math>') == display


def test_delimiters_default_is_none():
    converter = mathconv.Converter()
    assert converter.convert(DISPLAY_SUM) == "x + 2"


def test_prefer_carried_tex_defaults_to_false():
    assert mathconv.Converter().convert(ANNOTATED) == "x"


def test_prefer_carried_tex_uses_annotation_then_alttext():
    converter = mathconv.Converter(prefer_carried_tex=True)
    assert converter.result(ANNOTATED).taken_from == "annotation"
    assert converter.result(ALTTEXT_ONLY).taken_from == "alttext"
    assert converter.convert(ALTTEXT_ONLY) == "y"


def test_prefer_carried_tex_converts_markup_without_carried_tex():
    result = mathconv.Converter(prefer_carried_tex=True).result(SUM)
    assert (result.output, result.taken_from) == ("x + 2", "markup")


def test_delimiters_wrap_carried_tex():
    converter = mathconv.Converter(prefer_carried_tex=True, delimiters="dollar")
    assert converter.convert(ANNOTATED) == "$x^2$"


def test_labels_are_kept_by_default():
    assert mathconv.convert(NUMBERED) == "x \\tag*{(1)}"
    assert mathconv.convert(NUMBERED, target="text") == "x (1)"


@pytest.mark.parametrize("target", ["latex", "text"])
def test_drop_labels_leaves_labels_out_without_fallback(target):
    result = mathconv.Converter(target=target, drop_labels=True).result(NUMBERED)
    assert (result.output, result.fallbacks) == ("x", [])


def test_options_of_other_formats_do_not_change_the_result():
    assert mathconv.Converter(prefer_carried_tex=False).convert(ANNOTATED) == "x"


# LaTeX input


def test_latex_source_normalises_latex_and_writes_text():
    assert mathconv.convert(r"$a \le \frac12$", source="latex") == r"a \leq \frac{1}{2}"
    assert mathconv.convert(r"\[a \le b\]", source="latex", target="text") == "a ≤ b"


def test_preamble_defines_macros_for_every_formula():
    converter = mathconv.Converter(source="latex", preamble=r"\newcommand{\R}{\mathbb{R}}")
    assert converter.convert_batch([r"$x \in \R$", r"$\R^2$"]) == [
        r"x \in \mathbb{R}",
        r"\mathbb{R}^2",
    ]


def test_preamble_skips_what_is_not_a_definition_and_yields_to_the_formula():
    preamble = r"\usepackage{amsmath} \newcommand{\R}{\mathbb{R}} \DeclareMathOperator{\tr}{tr}"
    converter = mathconv.Converter(source="latex", preamble=preamble)
    assert converter.convert(r"$\tr A + \R$") == r"\operatorname{tr} A + \mathbb{R}"
    assert converter.convert(r"\renewcommand{\R}{X} \R") == "X"
    assert converter.convert(r"\R") == r"\mathbb{R}"


@pytest.mark.parametrize(
    ("text", "output", "display"),
    [
        ("x", "x", False),
        ("$x$", "x", False),
        (r"\(x\)", "x", False),
        ("$$x$$", "x", True),
        (r"\[x\]", "x", True),
        (r"\begin{equation}x\end{equation}", "x", True),
        (r"$\begin{align}x\\y\end{align}$", r"\begin{aligned}x \\ y\end{aligned}", True),
    ],
)
def test_latex_delimiters_give_the_display_flag(text, output, display):
    result = mathconv.Converter(source="latex").result(text)
    assert (result.output, result.display, result.taken_from) == (output, display, "markup")


@pytest.mark.parametrize(
    ("text", "code", "detail", "output"),
    [
        (r"$\foo{x}$", "unknown-command", r"\foo", r"\foo{x}"),
        (r"\begin{tikzcd}a\end{tikzcd}", "unknown-environment", "tikzcd", None),
        ("$x^{2$", "unbalanced-group", "{", "x^2"),
        (r"\def\a{\a\a}\a", "macro-limit", r"\a", ""),
        ("$a$ and $b$", "extra-math", "1", "a"),
    ],
)
def test_latex_fallback_codes(text, code, detail, output):
    result = mathconv.Converter(source="latex").result(text)
    first = result.fallbacks[0]
    assert (first.code, first.detail) == (code, detail)
    if output is not None:
        assert result.output == output


def test_latex_keeps_mhchem_without_fallback():
    result = mathconv.Converter(source="latex").result(r"\ce{H2O} + \pu{3 mol}")
    assert (result.output, result.fallbacks) == (r"\ce{H2O} + \pu{3 mol}", [])


def test_latex_drop_labels_leaves_out_the_tag():
    numbered = r"\begin{equation} x \tag{1} \end{equation}"
    assert mathconv.convert(numbered, source="latex") == r"x \tag*{(1)}"
    assert mathconv.convert(numbered, source="latex", drop_labels=True) == "x"


def test_latex_batch_matches_single_conversions():
    formulas = [r"$\frac12$", r"\[a \le b\]", r"\newcommand{\x}{y} \x", r"\x", ""]
    converter = mathconv.Converter(source="latex")
    assert converter.convert_batch(formulas) == [converter.convert(f) for f in formulas]
    assert converter.convert_batch(formulas)[3] == r"\x"


# text input


def test_text_source_reads_typed_math():
    latex = mathconv.convert("sqrt(x^2 + 1) <= 1/2", source="text")
    assert latex == r"\sqrt{x^2 + 1} \leq \frac{1}{2}"
    assert mathconv.convert("a <= 1/2", source="text", target="mathml") == (
        "<math><mi>a</mi><mo>≤</mo><mfrac><mn>1</mn><mn>2</mn></mfrac></math>"
    )


@pytest.mark.parametrize("formula", [SUM, LESS_OR_EQUAL, NUMBERED])
def test_text_output_reads_back_as_the_same_text(formula):
    text = mathconv.convert(formula, target="text")
    assert mathconv.convert(text, source="text", target="text") == text


def test_text_batch_matches_single_conversions():
    formulas = ["x^2", "a / b", "binom(n, k)", "{x, x > 0; -x, otherwise", ""]
    converter = mathconv.Converter(source="text")
    assert converter.convert_batch(formulas) == [converter.convert(f) for f in formulas]


# construction errors


@pytest.mark.parametrize(
    "arguments",
    [
        {"source": "tex"},
        {"source": "MathML"},
        {"target": "html"},
        {"target": ""},
        {"delimiters": "brackets"},
        {"unknown_option": True},
        {"target": "text", "delimiters": "dollar"},
        {"source": "latex", "prefer_carried_tex": True},
        {"source": "text", "preamble": r"\newcommand{\R}{\mathbb{R}}"},
        {"source": "text", "drop_labels": True},
        {"target": "text", "delimiters": "none"},
        {"target": "text", "prefer_carried_tex": True},
    ],
)
def test_construction_raises_value_error(arguments):
    with pytest.raises(ValueError):
        mathconv.Converter(**arguments)


def test_error_message_names_the_problem():
    with pytest.raises(ValueError, match="html"):
        mathconv.Converter(target="html")
    with pytest.raises(ValueError, match="unknown_option"):
        mathconv.Converter(unknown_option=1)


@pytest.mark.parametrize(
    "arguments",
    [
        {"drop_labels": 1},
        {"prefer_carried_tex": "yes"},
        {"delimiters": None},
        {"source": "latex", "preamble": 1},
    ],
)
def test_option_of_the_wrong_type_raises_type_error(arguments):
    with pytest.raises(TypeError):
        mathconv.Converter(**arguments)


# input errors


@pytest.mark.parametrize("bad", [b"<math/>", None, 1, ["<math/>"], bytearray(b"x")])
def test_non_str_input_raises_type_error(bad):
    converter = mathconv.Converter()
    with pytest.raises(TypeError):
        mathconv.convert(bad)
    with pytest.raises(TypeError):
        converter.convert(bad)
    with pytest.raises(TypeError):
        converter.result(bad)


def test_batch_with_a_non_str_item_raises_type_error():
    converter = mathconv.Converter()
    with pytest.raises(TypeError):
        converter.convert_batch([SUM, b"<math/>", SUM])  # type: ignore[list-item]
    with pytest.raises(TypeError):
        converter.result_batch([SUM, 3])  # type: ignore[list-item]


def test_batch_rejects_a_single_str_and_non_iterables():
    converter = mathconv.Converter()
    with pytest.raises(TypeError):
        converter.convert_batch(SUM)
    with pytest.raises(TypeError):
        converter.result_batch(5)  # type: ignore[arg-type]


def test_input_with_lone_surrogate_is_converted():
    assert "x" in mathconv.convert("<math><mi>x\ud800</mi></math>")


def test_batch_input_with_lone_surrogate_is_converted():
    texts = [SUM, "<math><mi>x\ud800</mi></math>", SUM]
    converter = mathconv.Converter()
    assert converter.convert_batch(texts) == [converter.convert(t) for t in texts]
    assert [r.output for r in converter.result_batch(texts)] == converter.convert_batch(texts)


# the result


def test_result_fields_and_types():
    result = mathconv.Converter().result(DISPLAY_SUM)
    assert isinstance(result, mathconv.Result)
    assert type(result.output) is str
    assert type(result.display) is bool
    assert type(result.taken_from) is str
    assert type(result.fallbacks) is list
    assert result.output == "x + 2"
    assert result.display is True
    assert result.taken_from == "markup"
    assert result.fallbacks == []


def test_display_flag():
    converter = mathconv.Converter()
    assert converter.result(SUM).display is False
    assert converter.result('<math display="inline"><mi>a</mi></math>').display is False
    assert converter.result(DISPLAY_SUM).display is True


def test_result_output_matches_convert():
    for target in ("latex", "text"):
        converter = mathconv.Converter(target=target)
        assert converter.result(LESS_OR_EQUAL).output == converter.convert(LESS_OR_EQUAL)


def test_result_is_read_only():
    result = mathconv.Converter().result(SUM)
    with pytest.raises(AttributeError):
        result.output = "y"  # type: ignore[misc]


def test_result_fallbacks_returns_equal_lists_of_the_same_fallbacks():
    result = mathconv.Converter().result("<math><foo>ab</foo><bar/></math>")
    assert [f.code for f in result.fallbacks] == ["unknown-element", "unknown-element"]
    assert result.fallbacks is not result.fallbacks
    assert result.fallbacks[0] is result.fallbacks[0]


def test_fallback_fields():
    (fallback,) = mathconv.Converter().result("<math><foo>ab</foo></math>").fallbacks
    assert isinstance(fallback, mathconv.Fallback)
    assert type(fallback.code) is str
    assert type(fallback.detail) is str
    assert (fallback.code, fallback.detail) == ("unknown-element", "foo")


def test_reprs_show_the_fields():
    result = mathconv.Converter().result("<math><foo>ab</foo></math>")
    assert "ab" in repr(result)
    assert "unknown-element" in repr(result.fallbacks[0])
    assert "foo" in repr(result.fallbacks[0])


@pytest.mark.parametrize(
    ("text", "code", "detail", "output"),
    [
        ("<mi>x</mi>", "no-math", "", ""),
        ("<math><mi>a</mi></math><math><mi>b</mi></math>", "extra-math", "1", "a"),
        ("<math><foo>ab</foo></math>", "unknown-element", "foo", "ab"),
        ('<math><mglyph alt="ab"/></math>', "glyph", None, "ab"),
        ("<math><mi>&foo;</mi></math>", "unknown-entity", "&foo;", None),
    ],
)
def test_fallback_codes(text, code, detail, output):
    result = mathconv.Converter().result(text)
    first = result.fallbacks[0]
    assert first.code == code
    if detail is not None:
        assert first.detail == detail
    if output is not None:
        assert result.output == output


def test_fallbacks_are_in_input_order():
    result = mathconv.Converter().result("<math><foo/><mglyph alt='g'/><bar/></math>")
    assert [f.code for f in result.fallbacks] == ["unknown-element", "glyph", "unknown-element"]
    assert [f.detail for f in result.fallbacks][::2] == ["foo", "bar"]


def test_depth_limit():
    depth = 300
    text = "<math>" + "<mrow>" * depth + "<mi>x</mi>" + "</mrow>" * depth + "</math>"
    codes = [f.code for f in mathconv.Converter().result(text).fallbacks]
    assert "depth-limit" in codes


def test_carried_tex_has_no_fallbacks():
    text = '<math alttext="y"><foo>ab</foo></math>'
    result = mathconv.Converter(prefer_carried_tex=True).result(text)
    assert (result.taken_from, result.fallbacks) == ("alttext", [])


# input handling


def test_only_the_first_math_element_is_converted():
    text = "text <math><mi>a</mi></math> middle <math><mi>b</mi></math> end"
    result = mathconv.Converter().result(text)
    assert result.output == "a"
    assert [(f.code, f.detail) for f in result.fallbacks] == [("extra-math", "1")]


def test_input_without_math_gives_empty_output_and_no_math():
    result = mathconv.Converter().result("no formula here")
    assert (result.output, [f.code for f in result.fallbacks]) == ("", ["no-math"])
    assert mathconv.convert("") == ""


def test_broken_markup_is_not_an_error():
    result = mathconv.Converter().result("<math><mfrac><mi>a</mi>")
    assert isinstance(result.output, str)


def test_unicode_input_and_output():
    assert mathconv.convert("<math><mi>α</mi></math>", target="text") == "α"


# batches


def test_batch_keeps_input_order():
    texts = [f"<math><mn>{n}</mn></math>" for n in range(200)]
    converter = mathconv.Converter()
    assert converter.convert_batch(texts) == [str(n) for n in range(200)]
    assert [r.output for r in converter.result_batch(texts)] == [str(n) for n in range(200)]


def test_batch_matches_single_conversions():
    texts = [SUM, LESS_OR_EQUAL, DISPLAY_SUM, ANNOTATED, "none", "<math><foo>q</foo></math>"]
    converter = mathconv.Converter(delimiters="paren")
    assert converter.convert_batch(texts) == [converter.convert(t) for t in texts]
    for batch, single in zip(
        converter.result_batch(texts), map(converter.result, texts), strict=True
    ):
        assert batch.output == single.output
        assert batch.display == single.display
        assert batch.taken_from == single.taken_from
        assert [(f.code, f.detail) for f in batch.fallbacks] == [
            (f.code, f.detail) for f in single.fallbacks
        ]


def test_batch_returns_lists():
    converter = mathconv.Converter()
    assert type(converter.convert_batch([SUM])) is list
    assert type(converter.result_batch([SUM])) is list
    assert converter.convert_batch([]) == []
    assert converter.result_batch([]) == []


def test_batch_accepts_any_iterable_of_str():
    converter = mathconv.Converter()
    expected = ["x + 2", "\\alpha \\leq \\beta"]
    assert converter.convert_batch(t for t in [SUM, LESS_OR_EQUAL]) == expected
    assert converter.convert_batch((SUM, LESS_OR_EQUAL)) == expected
    assert converter.convert_batch(iter([SUM, LESS_OR_EQUAL])) == expected
    assert converter.convert_batch(dict.fromkeys([SUM, LESS_OR_EQUAL])) == expected
    assert [r.output for r in converter.result_batch({SUM})] == ["x + 2"]


def test_batch_formulas_are_independent():
    texts = ["<math><mfrac><mi>a</mi>", SUM, "<math><foo>", "none", SUM]
    converter = mathconv.Converter()
    results = converter.result_batch(texts)
    assert results[1].output == "x + 2"
    assert results[4].output == "x + 2"
    assert results[4].fallbacks == []
    assert results[3].fallbacks[0].code == "no-math"
    assert [r.output for r in results] == converter.convert_batch(texts)


def test_batch_results_are_independent_objects():
    results = mathconv.Converter().result_batch(["<math><foo>a</foo></math>"] * 3)
    assert len({id(r) for r in results}) == 3
    assert [f.detail for r in results for f in r.fallbacks] == ["foo"] * 3


def test_converter_is_usable_from_several_threads():
    converter = mathconv.Converter()
    failures = []

    def work(n):
        for _ in range(200):
            if converter.convert(f"<math><mn>{n}</mn></math>") != str(n):
                failures.append(n)
        if converter.convert_batch([f"<math><mn>{n}</mn></math>"] * 50) != [str(n)] * 50:
            failures.append(n)

    threads = [threading.Thread(target=work, args=(n,)) for n in range(8)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()
    assert failures == []


def test_batch_lets_another_thread_run():
    converter = mathconv.Converter()
    formula = "<math>" + "<mi>a</mi><mo>+</mo>" * 100 + "<mi>b</mi></math>"
    ticks = 0
    running = True

    def tick():
        nonlocal ticks
        while running:
            ticks += 1
            time.sleep(0)

    ticker = threading.Thread(target=tick)
    ticker.start()
    try:
        count = 1000
        while True:
            texts = [formula] * count
            before = ticks
            started = time.perf_counter()
            converter.convert_batch(texts)
            elapsed = time.perf_counter() - started
            progress = ticks - before
            if elapsed >= 0.3:
                break
            count *= 2
    finally:
        running = False
        ticker.join()
    assert progress > 10, f"another thread ran {progress} times during a {elapsed:.2f} s batch"
