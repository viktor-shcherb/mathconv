// The formulas of the examples menu. Each shows one part of the
// converter; `options` are applied with the example.

export const EXAMPLES = [
  {
    name: "Square root",
    mathml: `<math>
  <msqrt>
    <msup><mi>x</mi><mn>2</mn></msup>
    <mo>+</mo>
    <mn>1</mn>
  </msqrt>
</math>`,
  },
  {
    name: "Quadratic formula",
    mathml: `<math display="block">
  <mi>x</mi>
  <mo>=</mo>
  <mfrac>
    <mrow>
      <mo>&minus;</mo><mi>b</mi>
      <mo>&PlusMinus;</mo>
      <msqrt>
        <msup><mi>b</mi><mn>2</mn></msup>
        <mo>&minus;</mo>
        <mn>4</mn><mi>a</mi><mi>c</mi>
      </msqrt>
    </mrow>
    <mrow><mn>2</mn><mi>a</mi></mrow>
  </mfrac>
</math>`,
  },
  {
    name: "Sum with limits",
    mathml: `<math display="block">
  <munderover>
    <mo>&sum;</mo>
    <mrow><mi>k</mi><mo>=</mo><mn>1</mn></mrow>
    <mi>n</mi>
  </munderover>
  <msup><mi>k</mi><mn>2</mn></msup>
  <mo>=</mo>
  <mfrac>
    <mrow>
      <mi>n</mi>
      <mo>(</mo><mi>n</mi><mo>+</mo><mn>1</mn><mo>)</mo>
      <mo>(</mo><mn>2</mn><mi>n</mi><mo>+</mo><mn>1</mn><mo>)</mo>
    </mrow>
    <mn>6</mn>
  </mfrac>
</math>`,
  },
  {
    name: "Integral",
    mathml: `<math display="block">
  <msubsup>
    <mo>&int;</mo>
    <mn>0</mn>
    <mi>&infin;</mi>
  </msubsup>
  <msup>
    <mi>e</mi>
    <mrow><mo>&minus;</mo><msup><mi>x</mi><mn>2</mn></msup></mrow>
  </msup>
  <mspace width="0.167em"/>
  <mi>d</mi><mi>x</mi>
  <mo>=</mo>
  <mfrac><msqrt><mi>&pi;</mi></msqrt><mn>2</mn></mfrac>
</math>`,
  },
  {
    name: "Limit and function names",
    mathml: `<math>
  <munder>
    <mo movablelimits="true">lim</mo>
    <mrow><mi>x</mi><mo>&rarr;</mo><mn>0</mn></mrow>
  </munder>
  <mfrac>
    <mrow><mi>sin</mi><mo>&ApplyFunction;</mo><mi>x</mi></mrow>
    <mi>x</mi>
  </mfrac>
  <mo>=</mo>
  <mn>1</mn>
</math>`,
  },
  {
    name: "Subscripts, primes and accents",
    mathml: `<math>
  <msubsup><mi>x</mi><mi>i</mi><mo>&prime;</mo></msubsup>
  <mo>+</mo>
  <msub><mi>y</mi><mrow><mi>i</mi><mo>+</mo><mn>1</mn></mrow></msub>
  <mo>=</mo>
  <mover><mi>v</mi><mo>&rarr;</mo></mover>
  <mo>&sdot;</mo>
  <mover><mi>n</mi><mo>^</mo></mover>
</math>`,
  },
  {
    name: "Matrix in parentheses",
    mathml: `<math display="block">
  <mi>A</mi>
  <mo>=</mo>
  <mrow>
    <mo>(</mo>
    <mtable>
      <mtr><mtd><mi>a</mi></mtd><mtd><mi>b</mi></mtd></mtr>
      <mtr><mtd><mi>c</mi></mtd><mtd><mi>d</mi></mtd></mtr>
    </mtable>
    <mo>)</mo>
  </mrow>
</math>`,
  },
  {
    name: "Cases",
    mathml: `<math display="block">
  <mrow>
    <mo>|</mo><mi>x</mi><mo>|</mo>
  </mrow>
  <mo>=</mo>
  <mrow>
    <mo>{</mo>
    <mtable columnalign="left">
      <mtr><mtd><mi>x</mi></mtd><mtd><mtext>if&nbsp;</mtext><mi>x</mi><mo>&ge;</mo><mn>0</mn></mtd></mtr>
      <mtr><mtd><mo>&minus;</mo><mi>x</mi></mtd><mtd><mtext>otherwise</mtext></mtd></mtr>
    </mtable>
  </mrow>
</math>`,
  },
  {
    name: "Numbered equations",
    mathml: `<math display="block">
  <mtable>
    <mlabeledtr>
      <mtd><mtext>(1)</mtext></mtd>
      <mtd><mi>a</mi><mo>+</mo><mi>b</mi><mo>=</mo><mi>c</mi></mtd>
    </mlabeledtr>
    <mlabeledtr>
      <mtd><mtext>(2)</mtext></mtd>
      <mtd><mi>c</mi><mo>&minus;</mo><mi>b</mi><mo>=</mo><mi>a</mi></mtd>
    </mlabeledtr>
  </mtable>
</math>`,
  },
  {
    name: "Fenced binomial",
    mathml: `<math>
  <mfenced>
    <mfrac linethickness="0"><mi>n</mi><mi>k</mi></mfrac>
  </mfenced>
  <mo>=</mo>
  <mfrac>
    <mrow><mi>n</mi><mo>!</mo></mrow>
    <mrow><mi>k</mi><mo>!</mo><mo>(</mo><mi>n</mi><mo>&minus;</mo><mi>k</mi><mo>)</mo><mo>!</mo></mrow>
  </mfrac>
</math>`,
  },
  {
    name: "Content MathML",
    mathml: `<math>
  <apply><eq/>
    <apply><power/>
      <apply><plus/><ci>a</ci><ci>b</ci></apply>
      <cn>2</cn>
    </apply>
    <apply><plus/>
      <apply><power/><ci>a</ci><cn>2</cn></apply>
      <apply><times/><cn>2</cn><ci>a</ci><ci>b</ci></apply>
      <apply><power/><ci>b</ci><cn>2</cn></apply>
    </apply>
  </apply>
</math>`,
  },
  {
    name: "Carried TeX",
    options: { target: "latex", prefer_carried_tex: true },
    mathml: `<math alttext="E = mc^2">
  <semantics>
    <mrow>
      <mi>E</mi><mo>=</mo><mi>m</mi>
      <msup><mi>c</mi><mn>2</mn></msup>
    </mrow>
    <annotation encoding="application/x-tex">E = mc^{2}</annotation>
  </semantics>
</math>`,
  },
  {
    name: "With a fallback",
    mathml: `<math>
  <mi>n</mi>
  <mo>=</mo>
  <mstack>
    <mn>123</mn>
    <msrow><mo>+</mo><mn>456</mn></msrow>
    <msline/>
    <mn>579</mn>
  </mstack>
</math>`,
  },
];
