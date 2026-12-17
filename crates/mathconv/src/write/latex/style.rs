//! Enclosures and phantoms: `Enclosure` and `Phantom` nodes.

use super::Latex;
use crate::tree::{
    Dimensions, FractionLine, Kind, Layer, MathStyle, NodeId, Notations, Style, TextRef, Verbatim,
    VerbatimForm,
};
use crate::write::Writer;

/// Writes the content inside the commands of its notations, the first
/// outermost. A notation without a command is left out and recorded.
pub(super) fn enclosure(
    w: &mut Writer<'_, Latex>,
    id: NodeId,
    notations: Notations,
    names: TextRef,
) {
    w.record_undrawn(names);
    nest(w, id, &notations.layers());
}

fn nest(w: &mut Writer<'_, Latex>, id: NodeId, remaining: &[Option<Layer>]) {
    let Some((first, rest)) = remaining.split_first() else {
        w.children(id);
        return;
    };
    let Some(layer) = first else {
        nest(w, id, rest);
        return;
    };
    w.command(match layer {
        Layer::Box => "\\boxed",
        Layer::UpStrike => "\\cancel",
        Layer::DownStrike => "\\bcancel",
        Layer::CrossStrike => "\\xcancel",
        Layer::Top => "\\overline",
        Layer::Bottom => "\\underline",
        Layer::Radical => "\\sqrt",
    });
    w.open_group();
    nest(w, id, rest);
    w.close_group();
}

/// Writes phantom content as the command that keeps the dimensions it
/// keeps. Hidden content keeping width and some height or depth is
/// `\phantom`, only width `\hphantom`, only height or depth `\vphantom`;
/// shown content without height and depth is `\smash`, without height
/// `\smash[t]` and without depth `\smash[b]`. Content that
/// keeps nothing and is hidden is not written; any other shown content
/// is written plainly.
pub(super) fn phantom(w: &mut Writer<'_, Latex>, id: NodeId, shown: bool, kept: Dimensions) {
    let tall = kept.height || kept.depth;
    let command = match (shown, kept.width, tall) {
        (false, true, true) => "\\phantom",
        (false, true, false) => "\\hphantom",
        (false, false, true) => "\\vphantom",
        (true, _, false) => "\\smash",
        (true, _, true) if kept.height != kept.depth => {
            if kept.depth {
                "\\smash[t]"
            } else {
                "\\smash[b]"
            }
        }
        _ => {
            if shown {
                w.children(id);
            } else {
                w.hide(id);
            }
            return;
        }
    };
    w.command(command);
    w.open_group();
    w.children(id);
    w.close_group();
}

/// Writes a command or environment as its source wrote it: the head, then
/// each argument in braces or in the square brackets it had, then the
/// rows of an environment's body, which closes with `\end`.
pub(super) fn verbatim(w: &mut Writer<'_, Latex>, id: NodeId, verbatim: Verbatim) {
    let head = w.texts.get(verbatim.head);
    let (arguments, body) = w.verbatim_parts(id, verbatim);
    if verbatim.form == VerbatimForm::Environment {
        w.command("\\begin");
        w.open_group();
        w.out.push_str(head);
        w.close_group();
    } else {
        w.command(head);
    }
    for (index, argument) in arguments.enumerate() {
        let square = index < 16 && verbatim.square_brackets & (1 << index) != 0;
        if square {
            super::square_argument(w, argument);
        } else {
            w.open_group();
            if matches!(w.tree.kind(argument), Kind::Table { .. }) {
                rows(w, argument);
            } else {
                w.node(argument);
            }
            w.close_group();
        }
    }
    if let Some(body) = body {
        w.row_start();
        rows(w, body);
        w.cancel_space();
        w.out.push_str("\\end");
        w.open_group();
        w.out.push_str(head);
        w.close_group();
    }
}

/// Writes the rows of a table as the cells of the body or argument of a
/// command kept as written: `&` between cells, `\\` between rows, and
/// each row's label after its cells.
fn rows(w: &mut Writer<'_, Latex>, table: NodeId) {
    for (index, row) in w.tree.rows(table).enumerate() {
        if index > 0 {
            w.ask_space();
            w.command("\\\\");
            w.row_start();
        }
        for (column, cell) in row.cells.enumerate() {
            if column > 0 {
                w.ask_space();
                w.char('&');
                w.ask_space();
            }
            w.node(cell);
        }
        super::table::label(w, row.label, false);
    }
}

/// Writes content in a colour, as `\textcolor{red}{…}`, and in a math
/// style, as `{\displaystyle …}`, or `\dfrac` and `\tfrac` for a
/// fraction alone. A math style that the content has anyway is left out.
pub(super) fn style(w: &mut Writer<'_, Latex>, id: NodeId, style: Style) {
    let Some(content) = w.tree.children(id).next() else {
        return;
    };
    let colour = w.texts.get(style.colour);
    if !colour.is_empty() {
        w.command("\\textcolor");
        // A colour in a model, `[rgb]{1,0,0}`, is written as it stands.
        if colour.starts_with('[') {
            w.out.push_str(colour);
        } else {
            w.open_group();
            w.out.push_str(colour);
            w.close_group();
        }
        w.open_group();
    }
    let in_force = w.math_style();
    match style.math_style.filter(|&set| set != in_force) {
        None => w.node(content),
        Some(set) => {
            let sole = w.sole(content);
            let fraction = matches!(
                w.tree.kind(sole),
                Kind::Fraction {
                    line: FractionLine::Normal
                }
            );
            match set {
                MathStyle::Display if fraction => {
                    w.command("\\dfrac");
                    super::fraction::arguments(w, sole);
                }
                MathStyle::Text if fraction => {
                    w.command("\\tfrac");
                    super::fraction::arguments(w, sole);
                }
                _ => {
                    w.open_group();
                    w.command(match set {
                        MathStyle::Display => "\\displaystyle",
                        MathStyle::Text => "\\textstyle",
                        MathStyle::Script => "\\scriptstyle",
                        MathStyle::ScriptScript => "\\scriptscriptstyle",
                    });
                    w.node(content);
                    w.close_group();
                }
            }
        }
    }
    if !colour.is_empty() {
        w.close_group();
    }
}
