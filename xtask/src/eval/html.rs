//! The HTML report of the formulas that look different from their
//! reference, for judging the clusters by eye.
//!
//! Each cluster of the whole corpus shows a few of its formulas: the two
//! TeX strings, MathJax's drawing of each, and the drawings laid over
//! one another, the output in red and the reference in blue. The report
//! is written under `target/eval/` and holds formulas of whatever corpus
//! was evaluated, so it is never committed.

use std::fmt::Write as _;
use std::path::PathBuf;

use serde_json::{Value, json};

use super::Pair;
use super::tally::{Agreement, Cluster, Sample};
use crate::{Error, render, root};

/// Clusters shown for each kind of reference, most frequent first.
const CLUSTERS: usize = 15;

const STYLE: &str = "\
:root { color-scheme: light dark; --line: #8888; --muted: #777; }
body { font: 15px/1.45 system-ui, sans-serif; margin: 1.5rem auto; max-width: 70rem; padding: 0 1rem; }
h2 { margin-top: 2.5rem; }
section { border-top: 1px solid var(--line); margin-top: 1.5rem; padding-top: .5rem; }
section h3 { margin: .2rem 0; }
.size { color: var(--muted); margin: 0 0 .5rem; }
table { border-collapse: collapse; width: 100%; }
td { border-top: 1px solid var(--line); padding: .4rem .5rem; vertical-align: middle; }
td.tex { font: 12px/1.35 ui-monospace, monospace; max-width: 22rem; overflow-wrap: anywhere; }
td.tex b { font-weight: 600; }
td.draw { text-align: center; }
td.draw svg { max-width: 14rem; height: auto; }
td.measure { color: var(--muted); font-size: 12px; white-space: nowrap; }
";

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The median of the values, 0 for none.
fn median<T: Copy + PartialOrd + Into<f64>>(values: &[T]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    sorted
        .get(sorted.len() / 2)
        .map_or(0.0, |&value| value.into())
}

/// The median displacement and the median number of unpaired
/// primitives of a cluster, as the scorecard and the report show them.
pub fn size(cluster: &Cluster) -> String {
    format!(
        "median displacement {:.2} em, median unpaired primitives {}",
        median(&cluster.shifts),
        median(
            &cluster
                .unpaired
                .iter()
                .map(|&n| u32::try_from(n).unwrap_or(u32::MAX))
                .collect::<Vec<_>>()
        )
    )
}

/// Writes `target/eval/report.html` for the LaTeX pair and returns its
/// path.
pub fn write(pairs: &[Pair]) -> Result<PathBuf, Error> {
    let Some(pair) = pairs.iter().find(|pair| pair.renders) else {
        return Err("no pair with LaTeX output to report".into());
    };
    let mut page = String::new();
    let _ = write!(
        page,
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>Visual disagreements</title><style>{STYLE}</style>\
         <h1>Outputs that look different from their reference</h1>\
         <p>Each cluster is a first differing token pair, output against \
         reference, and shows up to {} of its formulas. Output in red, \
         reference in blue, shared ink dark. Lengths are in em.</p>",
        super::tally::SAMPLES
    );
    let mut renderer = render::Renderer::start()?;
    for (kind, agreement) in &pair.total.latex.agreement {
        let _ = write!(page, "<h2>{} TeX</h2>", escape(kind));
        cluster_sections(&mut page, agreement, &mut renderer)?;
    }
    renderer.finish()?;
    let path = root().join("target/eval/report.html");
    std::fs::create_dir_all(root().join("target/eval"))?;
    std::fs::write(&path, page)?;
    Ok(path)
}

fn cluster_sections(
    page: &mut String,
    agreement: &Agreement,
    renderer: &mut render::Renderer,
) -> Result<(), Error> {
    let mut clusters: Vec<_> = agreement.looking_different.iter().collect();
    clusters.sort_by(|a, b| {
        b.1.example
            .count
            .cmp(&a.1.example.count)
            .then_with(|| a.0.cmp(b.0))
    });
    for ((output, reference), cluster) in clusters.into_iter().take(CLUSTERS) {
        let _ = write!(
            page,
            "<section><h3>output <code>{}</code> against reference <code>{}</code>: {} formulas</h3>\
             <p class=\"size\">{}</p><table>",
            escape(output),
            escape(reference),
            cluster.example.count,
            size(cluster)
        );
        let requests: Vec<Value> = cluster
            .samples
            .iter()
            .map(|sample| {
                json!({ "look": [sample.texts.output, sample.texts.rewritten], "display": sample.texts.display, "drawings": true })
            })
            .collect();
        let answers = renderer.ask(&requests)?;
        for (sample, answer) in cluster.samples.iter().zip(&answers) {
            sample_row(page, sample, answer);
        }
        page.push_str("</table></section>");
    }
    Ok(())
}

fn sample_row(page: &mut String, sample: &Sample, answer: &Value) {
    let drawings: Vec<&str> = answer["svg"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let _ = write!(
        page,
        "<tr><td class=\"tex\"><b>output</b> {}<br><b>reference</b> {}<br><b>as rewritten</b> {}</td>",
        escape(&sample.texts.output),
        escape(&sample.texts.reference),
        escape(&sample.texts.rewritten)
    );
    for drawing in &drawings {
        let _ = write!(page, "<td class=\"draw\">{drawing}</td>");
    }
    if drawings.is_empty() {
        page.push_str("<td colspan=\"3\">MathJax does not render it</td>");
    }
    let _ = write!(
        page,
        "<td class=\"measure\">{}<br>{} unpaired<br>{:.3} em<br>{}</td></tr>",
        escape(&sample.id),
        answer["unpaired"],
        answer["shift"].as_f64().unwrap_or(0.0),
        if sample.texts.display {
            "display"
        } else {
            "inline"
        }
    );
}
