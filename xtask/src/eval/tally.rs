//! Counts of the formulas of one group, and the examples that explain
//! them.

use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use crate::render::Difference;

/// Example ids kept for each failure.
const EXAMPLES: usize = 3;

/// How often a failure occurred, with the ids of the first formulas.
#[derive(Default)]
pub struct Example {
    pub count: u64,
    pub ids: Vec<String>,
}

impl Example {
    fn add(&mut self, id: &str) {
        self.count += 1;
        if self.ids.len() < EXAMPLES {
            self.ids.push(id.to_owned());
        }
    }
}

/// Formulas of a cluster kept for the report.
pub const SAMPLES: usize = 6;

/// The strings of one compared formula.
pub struct Texts {
    pub output: String,
    /// The reference as the corpus holds it.
    pub reference: String,
    /// The reference after the rules that apply to the comparison of
    /// drawings, which is what MathJax drew.
    pub rewritten: String,
    pub display: bool,
}

/// A formula of a cluster, with how its drawings differ.
pub struct Sample {
    pub id: String,
    pub texts: Texts,
}

/// A failure with the size of the visual difference of each formula.
#[derive(Default)]
pub struct Cluster {
    pub example: Example,
    /// The largest displacement of each formula, in em.
    pub shifts: Vec<f64>,
    /// The number of unpaired primitives of each formula.
    pub unpaired: Vec<u64>,
    /// The first formulas of the cluster.
    pub samples: Vec<Sample>,
}

impl Cluster {
    fn add(&mut self, id: &str, difference: &Difference, texts: &Texts) {
        self.example.add(id);
        self.shifts.push(difference.shift);
        self.unpaired.push(difference.unpaired);
        if self.samples.len() < SAMPLES {
            self.samples.push(Sample {
                id: id.to_owned(),
                texts: Texts {
                    output: texts.output.clone(),
                    reference: texts.reference.clone(),
                    rewritten: texts.rewritten.clone(),
                    display: texts.display,
                },
            });
        }
    }
}

/// Adds a formula to the failure of the key.
fn note<K: std::hash::Hash + Eq>(failures: &mut HashMap<K, Example>, key: K, id: &str) {
    failures.entry(key).or_default().add(id);
}

/// Why a reference cannot be compared: MathJax rejects it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Exclusion {
    /// It uses a control sequence that MathJax does not define, such as
    /// a macro of its document.
    UndefinedMacro,
    /// It holds a private-use character, which no font of MathJax draws.
    PrivateUse,
    /// Any other reason.
    Other,
}

impl Exclusion {
    pub fn name(self) -> &'static str {
        match self {
            Exclusion::UndefinedMacro => "undefined macro",
            Exclusion::PrivateUse => "private-use character",
            Exclusion::Other => "other",
        }
    }
}

/// How the output of one formula fared against the reference TeX.
pub enum Comparison {
    /// MathJax rejects the reference, so there is nothing to compare with.
    Unrenderable(Exclusion),
    /// MathJax rejects the output.
    OutputRejected,
    Compared {
        /// How MathJax's drawings of output and reference differ.
        drawn: Difference,
        /// The normalised output equals the normalised reference.
        identical: bool,
        /// Where the normalised strings first differ.
        difference: (String, String),
        texts: Texts,
    },
}

/// The reference TeX of one formula and what became of it.
pub struct Reference {
    pub kind: String,
    pub comparison: Comparison,
    /// The names of the rules that changed the reference before the
    /// comparison.
    pub rules: Vec<&'static str>,
}

/// What the renderers and the reference say about the LaTeX output of
/// one formula.
pub struct Verdict {
    /// The messages of the renderers that reject the output.
    pub katex: Option<String>,
    pub mathjax: Option<String>,
    pub reference: Option<Reference>,
    /// For a LaTeX input, whether KaTeX and MathJax accept it.
    /// For a LaTeX input, the message of each renderer that rejects it.
    pub input: Option<(Option<String>, Option<String>)>,
    /// Whether the input uses a macro definition of its document.
    pub preamble: bool,
}

/// One check of the outputs, such as idempotence: how many outputs it
/// was run on, how many passed, and the first difference of each that
/// did not.
#[derive(Default)]
pub struct Check {
    pub checked: u64,
    pub held: u64,
    /// The outputs that fail the check, by the first tokens where the
    /// two strings it compares differ.
    pub failures: HashMap<(String, String), Example>,
}

/// The comparison with the reference TeX of one kind.
#[derive(Default)]
pub struct Agreement {
    pub references: u64,
    /// References that MathJax rejects; they leave the counts below.
    pub unrenderable: u64,
    /// Outputs that MathJax rejects, with a reference it renders; they
    /// leave the counts below too.
    pub output_rejected: u64,
    /// The rejected references, by reason.
    pub excluded: BTreeMap<Exclusion, u64>,
    /// References changed by each rule before the comparison.
    pub rewritten: BTreeMap<&'static str, u64>,
    /// Outputs whose drawing is the same as the reference's.
    pub same_drawing: u64,
    /// Outputs whose drawing looks like the reference's.
    pub alike: u64,
    pub identical: u64,
    /// Outputs that look different, by first differing tokens.
    pub looking_different: HashMap<(String, String), Cluster>,
    /// Outputs that look alike but are spelled differently.
    pub looking_alike: HashMap<(String, String), Cluster>,
}

impl Agreement {
    /// References that were compared.
    pub fn compared(&self) -> u64 {
        self.references - self.unrenderable - self.output_rejected
    }
}

/// The measures of the LaTeX target.
#[derive(Default)]
pub struct Latex {
    pub katex: u64,
    pub mathjax: u64,
    /// Rejections by renderer and message.
    pub rejections: HashMap<(&'static str, String), Example>,
    /// By kind of reference.
    pub agreement: BTreeMap<String, Agreement>,
    /// LaTeX inputs, and those that each renderer accepts.
    pub inputs: u64,
    pub input_katex: u64,
    /// Inputs a renderer rejects, by renderer and class of message.
    pub input_rejections: HashMap<(&'static str, String), Example>,
    /// Outputs that each renderer accepts, of the inputs it accepts.
    pub kept_katex: u64,
    pub kept_mathjax: u64,
    /// Outputs a renderer rejects although it accepts the input, by
    /// renderer and message.
    pub lost: HashMap<(&'static str, String), Example>,
    pub input_mathjax: u64,
    /// Of the inputs that use their document's macro definitions: how
    /// many, those that each renderer accepts with the definitions, and
    /// the outputs that each accepts.
    pub macro_inputs: u64,
    pub macro_input_katex: u64,
    pub macro_input_mathjax: u64,
    pub macro_katex: u64,
    pub macro_mathjax: u64,
}

impl Latex {
    /// Counts a LaTeX input: whether each renderer accepts it and,
    /// where it does, the output.
    fn add_input(
        &mut self,
        id: &str,
        verdict: &Verdict,
        (katex_message, mathjax_message): &(Option<String>, Option<String>),
    ) {
        let (katex, mathjax) = (katex_message.is_none(), mathjax_message.is_none());
        for (renderer, message) in [("KaTeX", katex_message), ("MathJax", mathjax_message)] {
            if let Some(message) = message {
                let with = if verdict.preamble { "with" } else { "without" };
                note(
                    &mut self.input_rejections,
                    (
                        renderer,
                        format!("{with} document macros: {}", input_class(message)),
                    ),
                    id,
                );
            }
        }
        self.inputs += 1;
        self.input_katex += u64::from(katex);
        self.input_mathjax += u64::from(mathjax);
        if verdict.preamble {
            self.macro_inputs += 1;
            self.macro_input_katex += u64::from(katex);
            self.macro_input_mathjax += u64::from(mathjax);
            self.macro_katex += u64::from(verdict.katex.is_none());
            self.macro_mathjax += u64::from(verdict.mathjax.is_none());
        }
        for (renderer, input, output, kept) in [
            ("KaTeX", katex, &verdict.katex, &mut self.kept_katex),
            ("MathJax", mathjax, &verdict.mathjax, &mut self.kept_mathjax),
        ] {
            match (input, output) {
                (true, None) => *kept += 1,
                (true, Some(message)) => {
                    note(&mut self.lost, (renderer, message.clone()), id);
                }
                (false, _) => {}
            }
        }
    }
}

/// Counts of the formulas of one group.
#[derive(Default)]
pub struct Tally {
    pub formulas: u64,
    /// Formulas converted with no fallback at all.
    pub clean: u64,
    /// Formulas with at least one fallback of the code, by code.
    pub codes: BTreeMap<&'static str, u64>,
    /// Formulas with a fallback signature: code and detail.
    pub signatures: HashMap<(&'static str, String), Example>,
    /// Time spent converting; zero when it was not measured.
    pub elapsed: Duration,
    /// The checks of the target's outputs, by name.
    pub checks: BTreeMap<&'static str, Check>,
    /// Set for the LaTeX target.
    pub latex: Latex,
}

impl Tally {
    /// Counts one formula; `codes` are its distinct fallbacks, and
    /// `checks` the result of each check of its output: none when it
    /// holds, the first difference when it does not.
    pub fn add(
        &mut self,
        id: &str,
        codes: &[(&'static str, String)],
        checks: &[(&'static str, Option<(String, String)>)],
        verdict: Option<&Verdict>,
    ) {
        self.formulas += 1;
        if codes.is_empty() {
            self.clean += 1;
        }
        let mut last = None;
        for (code, detail) in codes {
            if last != Some(code) {
                *self.codes.entry(code).or_default() += 1;
                last = Some(code);
            }
            note(&mut self.signatures, (*code, detail.clone()), id);
        }
        for (name, failure) in checks {
            let check = self.checks.entry(name).or_default();
            check.checked += 1;
            match failure {
                None => check.held += 1,
                Some(difference) => note(&mut check.failures, difference.clone(), id),
            }
        }
        if let Some(verdict) = verdict {
            self.add_verdict(id, verdict);
        }
    }

    fn add_verdict(&mut self, id: &str, verdict: &Verdict) {
        let latex = &mut self.latex;
        for (renderer, message, accepted) in [
            ("KaTeX", &verdict.katex, &mut latex.katex),
            ("MathJax", &verdict.mathjax, &mut latex.mathjax),
        ] {
            match message {
                None => *accepted += 1,
                Some(message) => note(&mut latex.rejections, (renderer, message.clone()), id),
            }
        }
        if let Some(input) = &verdict.input {
            latex.add_input(id, verdict, input);
        }
        let Some(reference) = &verdict.reference else {
            return;
        };
        let agreement = latex.agreement.entry(reference.kind.clone()).or_default();
        agreement.references += 1;
        for rule in &reference.rules {
            *agreement.rewritten.entry(rule).or_default() += 1;
        }
        match &reference.comparison {
            Comparison::Unrenderable(reason) => {
                agreement.unrenderable += 1;
                *agreement.excluded.entry(*reason).or_default() += 1;
            }
            Comparison::OutputRejected => agreement.output_rejected += 1,
            Comparison::Compared {
                drawn,
                identical,
                difference,
                texts,
            } => {
                agreement.same_drawing += u64::from(drawn.identical());
                agreement.alike += u64::from(drawn.alike());
                agreement.identical += u64::from(*identical);
                let clusters = if !drawn.alike() {
                    Some(&mut agreement.looking_different)
                } else if !identical {
                    Some(&mut agreement.looking_alike)
                } else {
                    None
                };
                if let Some(clusters) = clusters {
                    clusters
                        .entry(difference.clone())
                        .or_default()
                        .add(id, drawn, texts);
                }
            }
        }
    }
}

/// The class of a renderer's message about a LaTeX input: the undefined
/// command or environment it names, or the message itself.
fn input_class(message: &str) -> String {
    for marker in [
        "Undefined control sequence",
        "No such environment",
        "Unknown environment",
    ] {
        if message.contains(marker) {
            return marker.to_owned();
        }
    }
    message.chars().take(60).collect()
}
