//! The README coverage tables and the scorecard.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use super::html;
use super::rules::Rule;
use super::tally::{Agreement, Cluster, Example, Tally};
use super::{AGREES_WITH_LATEX, DATASET_URL, IDEMPOTENT, Pair, REVISION, ROUND_TRIP};
use crate::throughput::{self, Throughput};

/// Entries listed per failure kind for the whole corpus and for a group.
const TOP_TOTAL: usize = 20;
const TOP_GROUP: usize = 5;

/// A column of a README table.
struct Column {
    header: &'static str,
    right: bool,
    /// Whether the column applies to a target format.
    applies: fn(&str) -> bool,
    cell: fn(&Pair, Option<&Throughput>) -> String,
}

/// Whether the target is LaTeX, which the renderers judge.
fn latex(target: &str) -> bool {
    target == "latex"
}

/// The columns of the README tables, in order; each table has the
/// columns that apply to its target format. A further measurement is
/// one more entry here.
const COLUMNS: &[Column] = &[
    Column {
        header: "From",
        right: false,
        applies: |_| true,
        cell: |pair, _| pair.source.to_owned(),
    },
    Column {
        header: "Formulas",
        right: true,
        applies: |_| true,
        cell: |pair, _| thousands(pair.total.formulas),
    },
    Column {
        header: "Fully converted",
        right: true,
        applies: |_| true,
        cell: |pair, _| percent(pair.total.clean, pair.total.formulas),
    },
    Column {
        header: "Accepted by KaTeX",
        right: true,
        applies: latex,
        cell: |pair, _| percent(pair.total.latex.katex, pair.total.formulas),
    },
    Column {
        header: "Accepted by MathJax",
        right: true,
        applies: latex,
        cell: |pair, _| percent(pair.total.latex.mathjax, pair.total.formulas),
    },
    Column {
        header: IDEMPOTENT,
        right: true,
        applies: |target| readable(target),
        cell: |pair, _| check(pair, IDEMPOTENT),
    },
    Column {
        header: AGREES_WITH_LATEX,
        right: true,
        applies: |target| target == "text",
        cell: |pair, _| check(pair, AGREES_WITH_LATEX),
    },
    Column {
        header: ROUND_TRIP,
        right: true,
        applies: |target| target != "latex" && readable(target),
        cell: |pair, _| check(pair, ROUND_TRIP),
    },
    Column {
        header: "Looks like author's LaTeX",
        right: true,
        applies: latex,
        cell: |pair, _| like_reference(pair, "author"),
    },
    Column {
        header: "Looks like normalised LaTeX",
        right: true,
        applies: latex,
        cell: |pair, _| like_reference(pair, "normalised"),
    },
    Column {
        header: SPEED,
        right: true,
        applies: |_| true,
        cell: |pair, throughput| {
            throughput
                .and_then(|t| {
                    let pair = format!("{}-{}", pair.source, pair.target);
                    throughput::typical_rate(t, "python", "convert_batch", &pair).ok()
                })
                .map_or_else(|| "-".to_owned(), throughput::rounded)
        },
    },
];

/// The header of the speed column.
const SPEED: &str = "Formulas a second";

/// Whether the engine reads the format, so that its output can be
/// converted again.
fn readable(format: &str) -> bool {
    mathconv::Source::ALL
        .iter()
        .any(|source| source.name() == format)
}

/// The share of the outputs checked that pass a check; a dash when none
/// was checked.
fn check(pair: &Pair, name: &str) -> String {
    pair.total
        .checks
        .get(name)
        .map_or_else(|| "-".to_owned(), |c| percent(c.held, c.checked))
}

/// The name of a target format as the heading of its table.
pub fn output_heading(target: &str) -> String {
    let name = match target {
        "latex" => "LaTeX",
        "mathml" => "MathML",
        "text" => "Text",
        other => other,
    };
    format!("{name} output")
}

/// The share of the compared references of one kind whose output looks
/// like the reference; a dash when there are none.
fn like_reference(pair: &Pair, kind: &str) -> String {
    pair.total
        .latex
        .agreement
        .get(kind)
        .map_or_else(|| "-".to_owned(), |a| percent(a.alike, a.compared()))
}

/// A count with commas between groups of three digits, as in `20,000`.
fn thousands(count: u64) -> String {
    let digits = count.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// A share as a percentage with one decimal, rounded down so that 100.0%
/// means every formula.
pub fn percent(part: u64, total: u64) -> String {
    if total == 0 {
        return "-".to_owned();
    }
    let tenths = part * 1000 / total;
    format!("{}.{}%", tenths / 10, tenths % 10)
}

/// The coverage tables, one for each target format with the formats it
/// is converted from, and the lines that name the corpus and define
/// the measures. `throughput` gives the speed column.
pub fn table(pairs: &[Pair], throughput: Option<&Throughput>) -> String {
    let mut out = String::new();
    let row = |cells: Vec<String>| format!("| {} |\n", cells.join(" | "));
    // A pair whose source format the corpus does not hold has no row.
    let measured: Vec<&Pair> = pairs
        .iter()
        .filter(|pair| pair.total.formulas > 0)
        .collect();
    let mut targets: Vec<&str> = Vec::new();
    for pair in &measured {
        if !targets.contains(&pair.target) {
            targets.push(pair.target);
        }
    }
    for target in targets {
        let columns: Vec<&Column> = COLUMNS.iter().filter(|c| (c.applies)(target)).collect();
        let _ = write!(out, "### {}\n\n", output_heading(target));
        out.push_str(&row(columns.iter().map(|c| c.header.to_owned()).collect()));
        out.push_str(&row(columns
            .iter()
            .map(|c| if c.right { "---:" } else { "---" }.to_owned())
            .collect()));
        for pair in measured.iter().filter(|pair| pair.target == target) {
            out.push_str(&row(columns
                .iter()
                .map(|c| (c.cell)(pair, throughput))
                .collect()));
        }
        out.push('\n');
    }
    // Each formula is converted to every target; it counts once. Text
    // input is the text output of the other formulas.
    let mut by_source: BTreeMap<&str, u64> = BTreeMap::new();
    for pair in measured.iter().filter(|pair| pair.source != "text") {
        let count = by_source.entry(pair.source).or_default();
        *count = (*count).max(pair.total.formulas);
    }
    let evaluated: u64 = by_source.values().sum();
    let _ = writeln!(
        out,
        "Measured on {} formulas held out for testing from the \
         [mathconv corpus]({DATASET_URL}/tree/{REVISION}) at revision `{}`; \
         the text input is the text output of each of them. \
         *Fully converted*: nothing was left unconverted. *Accepted*: the \
         renderer displays the LaTeX without error. *Idempotent*: the \
         output, converted again from its own format, comes out unchanged. \
         *Same as text of LaTeX output*: the text equals the text that the \
         LaTeX output of the formula converts to. *Round trip to LaTeX*: \
         the output, converted to LaTeX, gives the LaTeX output of the \
         formula. *Looks like*: the output \
         and the LaTeX input, or for other input the LaTeX that its source \
         also gives, look the same in MathJax, once the reference's \
         spellings that the output writes in one form, such as `\\ldots`, \
         are taken as that form. *Formulas a second*: typical formulas \
         converted through the Python package's `convert_batch` on one core \
         of {}, as measured for the README's speed.",
        thousands(evaluated),
        REVISION.get(..12).unwrap_or(REVISION),
        throughput.map_or("the benchmark machine", |t| t.runner.as_str()),
    );
    out
}

/// The detailed scorecard: per pair, per corpus source and per producer,
/// and the most frequent failures of each kind.
pub fn scorecard(pairs: &[Pair]) -> String {
    let mut out = String::new();
    for pair in pairs {
        let _ = writeln!(out, "== {} -> {} ==", pair.source, pair.target);
        write_tally(&mut out, "", pair, &pair.total, TOP_TOTAL);
        out.push_str("\nby corpus source:\n");
        for (name, tally) in &pair.by_source {
            let _ = writeln!(out, "\n  -- {name}");
            write_tally(&mut out, "  ", pair, tally, TOP_GROUP);
        }
        out.push_str("\nby producer:\n");
        for (name, tally) in &pair.by_producer {
            let _ = writeln!(out, "\n  -- {name}");
            write_measures(&mut out, "  ", pair, tally);
        }
        out.push('\n');
    }
    out
}

/// The measures and the failure lists of one group.
fn write_tally(out: &mut String, indent: &str, pair: &Pair, tally: &Tally, top: usize) {
    write_measures(out, indent, pair, tally);
    let _ = writeln!(out, "{indent}fallback codes (formulas with the code):");
    let mut codes: Vec<_> = tally.codes.iter().collect();
    codes.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    for (code, count) in codes {
        let _ = writeln!(
            out,
            "{indent}  {code}: {count} ({})",
            percent(*count, tally.formulas)
        );
    }
    write_top(
        out,
        indent,
        "most frequent fallbacks (code `detail`: formulas, examples)",
        &tally.signatures,
        top,
        &|(code, detail): &(&str, String)| format!("{code} `{}`", visible(detail)),
    );
    for (name, check) in &tally.checks {
        write_top(
            out,
            indent,
            &format!("{name}: failures (output `token` vs other `token`: formulas, examples)"),
            &check.failures,
            top,
            &|(output, other): &(String, String)| {
                format!("`{}` vs `{}`", visible(output), visible(other))
            },
        );
    }
    if !pair.renders {
        return;
    }
    write_top(
        out,
        indent,
        "inputs rejected (renderer, class: formulas, examples)",
        &tally.latex.input_rejections,
        top,
        &|(renderer, class): &(&str, String)| format!("{renderer}: {}", visible(class)),
    );
    write_top(
        out,
        indent,
        "outputs rejected where the input is accepted (renderer, message: formulas, examples)",
        &tally.latex.lost,
        top,
        &|(renderer, message): &(&str, String)| format!("{renderer}: {}", visible(message)),
    );
    write_top(
        out,
        indent,
        "most frequent renderer rejections (renderer, message: formulas, examples)",
        &tally.latex.rejections,
        top,
        &|(renderer, message): &(&str, String)| format!("{renderer}: {}", visible(message)),
    );
    for (kind, agreement) in &tally.latex.agreement {
        let show = |(output, reference): &(String, String)| {
            format!(
                "output `{}` vs reference `{}`",
                visible(output),
                visible(reference)
            )
        };
        write_clusters(
            out,
            indent,
            &format!("{kind} TeX: first differences of outputs that look different"),
            &agreement.looking_different,
            top,
            &show,
        );
        write_clusters(
            out,
            indent,
            &format!("{kind} TeX: first differences of outputs that look alike"),
            &agreement.looking_alike,
            top,
            &show,
        );
    }
}

/// The `top` most frequent clusters, most frequent first, ties by key,
/// each with the typical size of its visual difference.
fn write_clusters(
    out: &mut String,
    indent: &str,
    title: &str,
    clusters: &HashMap<(String, String), Cluster>,
    top: usize,
    show: &dyn Fn(&(String, String)) -> String,
) {
    if clusters.is_empty() {
        return;
    }
    let mut entries: Vec<_> = clusters.iter().collect();
    entries.sort_by(|a, b| {
        b.1.example
            .count
            .cmp(&a.1.example.count)
            .then_with(|| a.0.cmp(b.0))
    });
    let _ = writeln!(out, "{indent}{title}:");
    for (key, cluster) in entries.into_iter().take(top) {
        let _ = writeln!(
            out,
            "{indent}  {}: {} ({}), e.g. {}",
            show(key),
            cluster.example.count,
            html::size(cluster),
            cluster.example.ids.join(", ")
        );
    }
}

/// The text with each character that has no visible form, such as a
/// private-use code point or a combining mark, written as `\u{…}`.
fn visible(text: &str) -> String {
    text.chars().fold(String::new(), |mut out, c| {
        if c.escape_debug().to_string().starts_with("\\u") || c.is_control() {
            let _ = write!(out, "\\u{{{:x}}}", u32::from(c));
        } else {
            out.push(c);
        }
        out
    })
}

/// The count lines of a group.
fn write_measures(out: &mut String, indent: &str, pair: &Pair, tally: &Tally) {
    let _ = write!(
        out,
        "{indent}formulas {}, without fallback {}",
        tally.formulas,
        percent(tally.clean, tally.formulas)
    );
    let seconds = tally.elapsed.as_secs_f64();
    if seconds > 0.0 {
        #[allow(clippy::cast_precision_loss)]
        let rate = tally.formulas as f64 / seconds;
        let _ = write!(out, ", throughput {rate:.0} formulas/s on one core");
    }
    out.push('\n');
    for (name, check) in &tally.checks {
        let _ = writeln!(
            out,
            "{indent}{name}: {} of {}",
            percent(check.held, check.checked),
            check.checked
        );
    }
    if !pair.renders {
        return;
    }
    let _ = writeln!(
        out,
        "{indent}accepted by KaTeX {}, by MathJax {}",
        percent(tally.latex.katex, tally.formulas),
        percent(tally.latex.mathjax, tally.formulas)
    );
    if tally.latex.inputs > 0 {
        let _ = writeln!(
            out,
            "{indent}inputs accepted by KaTeX {}, by MathJax {}",
            percent(tally.latex.input_katex, tally.latex.inputs),
            percent(tally.latex.input_mathjax, tally.latex.inputs)
        );
        let _ = writeln!(
            out,
            "{indent}of the inputs each accepts, outputs accepted by KaTeX {}, by MathJax {}",
            percent(tally.latex.kept_katex, tally.latex.input_katex),
            percent(tally.latex.kept_mathjax, tally.latex.input_mathjax)
        );
    }
    if tally.latex.macro_inputs > 0 {
        let latex = &tally.latex;
        let _ = writeln!(
            out,
            "{indent}of {} inputs using document macros, inputs with their definitions accepted by KaTeX {}, by MathJax {}; outputs accepted by KaTeX {}, by MathJax {}",
            latex.macro_inputs,
            percent(latex.macro_input_katex, latex.macro_inputs),
            percent(latex.macro_input_mathjax, latex.macro_inputs),
            percent(latex.macro_katex, latex.macro_inputs),
            percent(latex.macro_mathjax, latex.macro_inputs)
        );
    }
    for (kind, agreement) in &tally.latex.agreement {
        write_agreement(out, indent, kind, agreement);
    }
}

fn write_agreement(out: &mut String, indent: &str, kind: &str, agreement: &Agreement) {
    let compared = agreement.compared();
    let _ = writeln!(
        out,
        "{indent}{kind} TeX: {} references, {} not rendered by MathJax and {} outputs not rendered by MathJax, excluded; \
         of {compared} compared, looks like the reference {} (drawn identically {}), \
         identical after normalisation {}",
        agreement.references,
        agreement.unrenderable,
        agreement.output_rejected,
        percent(agreement.alike, compared),
        percent(agreement.same_drawing, compared),
        percent(agreement.identical, compared),
    );
    if !agreement.excluded.is_empty() {
        let reasons: Vec<String> = agreement
            .excluded
            .iter()
            .map(|(reason, count)| format!("{} {count}", reason.name()))
            .collect();
        let _ = writeln!(out, "{indent}  excluded by reason: {}", reasons.join(", "));
    }
    if !agreement.rewritten.is_empty() {
        let _ = writeln!(out, "{indent}  references changed by each rule:");
        for rule in Rule::ALL {
            if let Some(count) = agreement.rewritten.get(rule.name()) {
                let _ = writeln!(out, "{indent}    {}: {count}", rule.name());
            }
        }
    }
}

/// The `top` most frequent entries of a failure map, most frequent
/// first, ties by key.
fn write_top<K: Ord>(
    out: &mut String,
    indent: &str,
    title: &str,
    failures: &HashMap<K, Example>,
    top: usize,
    show: &dyn Fn(&K) -> String,
) {
    if failures.is_empty() {
        return;
    }
    let mut entries: Vec<_> = failures.iter().collect();
    entries.sort_by(|a, b| b.1.count.cmp(&a.1.count).then_with(|| a.0.cmp(b.0)));
    let _ = writeln!(out, "{indent}{title}:");
    for (key, example) in entries.into_iter().take(top) {
        let _ = writeln!(
            out,
            "{indent}  {}: {}, e.g. {}",
            show(key),
            example.count,
            example.ids.join(", ")
        );
    }
}
