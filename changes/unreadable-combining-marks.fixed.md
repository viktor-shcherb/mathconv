A combining mark that KaTeX cannot read where it stands, such as the
stroke in `<mtext>g&#x336;</mtext>`, is left out of `\text{}` with an
`unmapped-character` fallback (#4): `\text{g}` instead of `\text{g̶}`.
