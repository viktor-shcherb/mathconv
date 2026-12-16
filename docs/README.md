# mathconv documentation

The documentation of mathconv, the converter of MathML and LaTeX to LaTeX, MathML and plain text, in two sections: a guide for users and internals for contributors.

## Guide

For people who convert formulas with mathconv. The first pages are
read in order; the reference pages at the end are for looking things up.

1. [Getting started](guide/01-getting-started.md): installation, a
   first conversion and what a conversion returns.

### Usage

2. [Python API reference](guide/02-python-api.md): every function,
   method and attribute, the errors and the threading behaviour.
3. [JavaScript API reference](guide/03-javascript-api.md): the npm
   package, loading its WebAssembly module, the API and its errors.
4. [Conversion options](guide/04-options.md): formats, delimiters,
   equation labels and carried TeX.
5. [Using the LaTeX output](guide/05-latex-output.md): rendering with
   KaTeX and MathJax, LaTeX packages, display mode, labels and text.

### Supported input

6. [Supported MathML](guide/06-supported-mathml.md): the elements and
   attributes that are converted, and the fallback codes.
7. [Supported LaTeX](guide/07-supported-latex.md): the commands and
   environments that are read, macros and preambles, and what is kept
   as written.
8. [Supported text](guide/08-supported-text.md): the plain-text math
   that is read, and what does not read back as it was written.

### Performance and troubleshooting

9. [Performance](guide/09-performance.md): the published throughput,
   batches and several cores.
10. [FAQ and troubleshooting](guide/10-faq.md): whole documents, empty
    output and renderer errors.

### Reference

11. [Concepts](guide/11-concepts.md): terms and background on MathML and
    LaTeX.
12. [LaTeX output style](guide/12-latex-style.md): the rules of the
    LaTeX output, each with examples.
13. [Text output](guide/13-text-output.md): the rules of the plain text
    output.
14. [MathML output](guide/14-mathml-output.md): the rules of the MathML
    output and the renderers that draw it.

## Internals

For people who work on mathconv. Read [Concepts](guide/11-concepts.md)
and the style rules first, then these pages in order, and
[Contributing](../CONTRIBUTING.md) for the development setup and the
checks.

1. [Architecture](internals/01-architecture.md): the math tree, the
   pipeline, the formats in code, the MathML reader, the rewrite rules
   and the writers.
2. [Project layout](internals/02-project-layout.md): where code goes,
   the repository tree, generated tables, packaging and the website.
3. [Testing](internals/03-testing.md): test cases, conversion checks,
   corpus evaluation and fuzzing.
4. [Benchmarks](internals/04-benchmarks.md): the benchmark set, the
   gate, CodSpeed, throughput, size and the allocation check.
5. [Adding a reader or a writer](internals/05-adding-a-format.md): the
   declaration, the interfaces, tables, tests, measurements and pages
   of a new format.
