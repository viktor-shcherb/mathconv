Lines of equations written as three columns, with the relation in a
column of its own, convert like the same lines in two columns:
`\begin{aligned}a & = b \\ c & = d\end{aligned}` instead of a `matrix`
or `array` with `a & = & b`, `cases` after an opening brace, and
`a = b; c = d` in text instead of `[a, = , b; c, = , d]`. A column of
left-aligned lines inside brackets is a one-column array,
`\left[\begin{array}{l}a = 1 \\ b = 2\end{array}\right]`, instead of an
`aligned` whose lines begin with `&`.
