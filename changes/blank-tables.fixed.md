A table whose cells all write nothing, such as one of empty cells or one emptied by malformed nested rows, is left out in every conversion, so converting the output again gives the same output.
A last row whose cells write nothing does not count as a line, however its cells came to be empty.
A table whose cells hold nothing but invisible operators is left out too, as MathML input reads it.
