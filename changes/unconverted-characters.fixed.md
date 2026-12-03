Fewer characters are kept as text with an `unmapped-character` fallback:
an accented letter inside a longer identifier is `\mathrm{r\hat{e}t}`
instead of `\mathrm{r\text{ê}t}`, a code point that the mathematical
alphanumeric blocks leave unassigned is its letter, U+1D455 as `h`, and
a space character such as U+2005 inside an identifier is a space
command, `\mathrm{a\ b}`. On the formulas held out for testing, 99.7%
now convert without a fallback, up from 99.5%.
