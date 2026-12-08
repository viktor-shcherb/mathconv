Combining accents with no other character before them stay text, and a precomposed symbol that is not a letter, such as `΅`, stays one character, so MathML output converts to itself.
A precomposed letter followed by typed combining accents, such as `Έ̈`, is its base letter under all the accents, as the letter alone is.
A styled letter of LaTeX input followed by a combining mark, such as `𝔸̔`, is its plain letter with the mark in its style, as MathML output then reads back.
