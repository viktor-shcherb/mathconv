A combining mark that KaTeX cannot read where it stands is left out of
`\text{}` and of identifiers with an `unmapped-character` fallback
(#4): a mark of U+0300 to U+036F other than the text accents, such as
the stroke in `<mtext>g&#x336;</mtext>`, which gives `\text{g}` instead
of `\text{g̶}`, and any mark of that block after a space or an escaped
character such as `\%`. Text output keeps the mark.
