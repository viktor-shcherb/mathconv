//! Counts of the formulas of one group, and the examples that explain
//! them.

use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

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

/// Adds a formula to the failure of the key.
fn note<K: std::hash::Hash + Eq>(failures: &mut HashMap<K, Example>, key: K, id: &str) {
    failures.entry(key).or_default().add(id);
}

/// Why a reference cannot be compared: KaTeX rejects it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Exclusion {
    /// It uses a control sequence that KaTeX does not define, such as
    /// a macro of its document.
    UndefinedMacro,
    /// It holds a private-use character, which no font of KaTeX draws.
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
    /// KaTeX rejects the reference, so there is nothing to compare with.
    Unrenderable(Exclusion),
    Compared {
        /// KaTeX renders output and reference to the same MathML.
        same: bool,
        /// The normalised output equals the normalised reference.
        identical: bool,
        /// Where the normalised strings first differ.
        difference: (String, String),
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
}

/// The comparison with the reference TeX of one kind.
#[derive(Default)]
pub struct Agreement {
    pub references: u64,
    /// References that KaTeX rejects; they leave the counts below.
    pub unrenderable: u64,
    /// The rejected references, by reason.
    pub excluded: BTreeMap<Exclusion, u64>,
    /// References changed by each rule before the comparison.
    pub rewritten: BTreeMap<&'static str, u64>,
    pub same_render: u64,
    pub identical: u64,
    /// Outputs that render differently, by first differing tokens.
    pub differently_rendered: HashMap<(String, String), Example>,
    /// Outputs that render the same but are spelled differently.
    pub differently_spelled: HashMap<(String, String), Example>,
}

impl Agreement {
    /// References that were compared.
    pub fn compared(&self) -> u64 {
        self.references - self.unrenderable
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
    /// Set for the LaTeX target.
    pub latex: Latex,
}

impl Tally {
    /// Counts one formula; `codes` are its distinct fallbacks.
    pub fn add(&mut self, id: &str, codes: &[(&'static str, String)], verdict: Option<&Verdict>) {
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
            Comparison::Compared {
                same,
                identical,
                difference,
            } => {
                agreement.same_render += u64::from(*same);
                agreement.identical += u64::from(*identical);
                if !same {
                    note(&mut agreement.differently_rendered, difference.clone(), id);
                } else if !identical {
                    note(&mut agreement.differently_spelled, difference.clone(), id);
                }
            }
        }
    }
}
