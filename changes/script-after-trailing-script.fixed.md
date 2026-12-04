A script after or on content that ends in a prime, a degree sign or a
subscript that is not its own script, such as a fence without a closing
delimiter or styled text that ends in a prime, makes no double
superscript or subscript, which LaTeX rejects: `(x_1{}_2` instead of
`(x_1_2`, and `{\mathrm{a}{}^{\circ}}^2` instead of
`\mathrm{a}{}^{\circ}^2`.
