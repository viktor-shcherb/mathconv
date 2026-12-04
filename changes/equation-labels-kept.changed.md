Row labels such as equation numbers are kept instead of left out (#5).
A display formula that a labelled table makes up gets `\tag*{(1)}` on
each line, in `align*` or `gather*` when it has several lines; anywhere
else a label follows its line, after `\qquad` in LaTeX and after a space
in text. The new MathML option `drop_labels=True` leaves labels out.
