//! Tables: `Table` nodes as `mtable`.

use super::Walk;
use crate::tree::{Align, Kind, Line, NodeId, TableRole};

impl Walk<'_> {
    /// Writes a table as an `mtable` of `mtr` rows, and of `mlabeledtr`
    /// rows, whose first cell is the label, when the table is labelled.
    /// The columns' alignment and the lines between columns and rows
    /// are attributes of the `mtable` when any differs from the default.
    /// A table of equations sets its cells in display style, and a matrix
    /// states that it does not.
    pub(super) fn table(&mut self, id: NodeId) {
        let Kind::Table { role, layout, .. } = self.tree.kind(id) else {
            return;
        };
        let columns = self.tree.columns(layout);
        if columns.is_empty() {
            self.out.push_str("<mrow/>");
            return;
        }
        self.out.push_str("<mtable");
        self.attribute(
            "displaystyle",
            if role == TableRole::Equations {
                "true"
            } else {
                "false"
            },
        );
        if columns.iter().any(|column| column.align != Align::Center) {
            self.attribute_list(
                "columnalign",
                columns.iter().map(|column| match column.align {
                    Align::Left => "left",
                    Align::Center => "center",
                    Align::Right => "right",
                }),
            );
        }
        let between = columns.get(..columns.len() - 1).unwrap_or_default();
        if between.iter().any(|column| column.line_after != Line::None) {
            self.attribute_list(
                "columnlines",
                between.iter().map(|column| line_name(column.line_after)),
            );
        }
        let row_lines = self.tree.row_lines(layout);
        if row_lines.iter().any(|&line| line != Line::None) {
            self.attribute_list("rowlines", row_lines.iter().map(|&line| line_name(line)));
        }
        self.out.push('>');
        for row in self.tree.rows(id) {
            let name = if row.label.is_some() {
                "mlabeledtr"
            } else {
                "mtr"
            };
            self.open(name);
            for cell in row.label.into_iter().chain(row.cells) {
                self.open("mtd");
                self.inferred(cell);
                self.close("mtd");
            }
            self.close(name);
        }
        self.out.push_str("</mtable>");
    }
}

fn line_name(line: Line) -> &'static str {
    match line {
        Line::None => "none",
        Line::Solid => "solid",
        Line::Dashed => "dashed",
    }
}
