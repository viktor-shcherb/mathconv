# mathconv documentation

The documentation of mathconv, the MathML to LaTeX and plain text converter, in two sections: a guide for users and internals for contributors.

## Guide

For people who convert formulas with mathconv. The first pages are
read in order; the last three are references to look things up in.

1. [Getting started](guide/01-getting-started.md): installation, a
   first conversion and what a conversion returns.
2. [Python API reference](guide/02-python-api.md): every function,
   method and attribute, the errors and the threading behaviour.
3. [JavaScript API reference](guide/03-javascript-api.md): the npm
   package, loading its WebAssembly module, the API and its errors.
4. [Conversion options](guide/04-options.md): formats, delimiters,
   equation labels and carried TeX.
5. [Using the LaTeX output](guide/05-latex-output.md): rendering with
   KaTeX and MathJax, LaTeX packages, display mode, labels and text.
6. [Supported MathML](guide/06-supported-mathml.md): the elements and
   attributes that are converted, and the fallback codes.
7. [Performance](guide/07-performance.md): the published throughput,
   batches and several cores.
8. [FAQ and troubleshooting](guide/08-faq.md): whole documents, empty
   output and renderer errors.
9. [Concepts](guide/09-concepts.md): terms and background on MathML and
   LaTeX.
10. [LaTeX output style](guide/10-latex-style.md): the rules of the
    LaTeX output, each with examples.
11. [Text output](guide/11-text-output.md): the rules of the plain text
    output.

## Internals

For people who work on mathconv. Read [Concepts](guide/09-concepts.md)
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
