Row labels such as equation numbers are kept (#5): a display formula
that a labelled table makes up gets `\tag*{(1)}` on each line, in
`align*` or `gather*` when it has several, and any other label follows
its line, after `\qquad` in LaTeX and after a space in text. The new
option `drop_labels=True` leaves labels out.
