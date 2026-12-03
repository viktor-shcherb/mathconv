The Python API offers `mathconv.convert` for one formula and
`mathconv.Converter`, which keeps the formats and options, converts
batches in input order with the GIL released, and returns `Result`
objects with the output, the display flag and the fallbacks. The
`delimiters` option wraps the output in `$…$` and `$$…$$` or in `\(…\)`
and `\[…\]` to match inline and display formulas, and
`prefer_carried_tex=True` returns the TeX that a formula carries in an
annotation or in `alttext`, when it is suitable, instead of converting
the markup.
