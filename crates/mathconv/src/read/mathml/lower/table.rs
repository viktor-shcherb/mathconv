//! Tables: `mtable`, `mtr`, `mlabeledtr`, `mtd`, and the alignment
//! elements `maligngroup` and `malignmark`.
//!
//! A table lowers to a `Table` node whose children are its cells, row by
//! row. Markup that is not well formed still gives a grid: elements
//! directly inside a table form one row between the `mtr` rows, and
//! elements directly inside a row are cells; shorter rows get empty
//! cells.

use super::{At, Lowering, is_dropped, is_whitespace};
use crate::read::mathml::names::{Attr, Name};
use crate::read::mathml::parse::ItemData;
use crate::tree::{Align, Column, Kind, Line, Slot, TableRole, Texts};

/// What the first pass over a table measures of one column.
#[derive(Clone, Copy, Debug, Default)]
pub struct ColumnFacts {
    /// The number of cells that show something.
    filled: u32,
}

/// One row of a table in the MathML tree: the sibling items from `next`
/// up to the item index `end`. Reading a cell advances `next`.
#[derive(Clone, Copy)]
struct RowSource {
    next: u32,
    end: u32,
    /// Whether the first item is the label of an `mlabeledtr`.
    label: bool,
    /// The depth of the cells.
    depth: u32,
}

/// The rows of a table: the items of an `mtable`, or one row alone.
#[derive(Clone, Copy)]
struct Rows {
    next: u32,
    end: u32,
    depth: u32,
    single: Option<RowSource>,
}

impl Lowering<'_> {
    /// Lowers a table, or a row or cell that stands outside one. A row
    /// outside a table is a table of that row, and a cell outside a table
    /// is a row; the alignment elements hold nothing.
    pub(super) fn table(&mut self, at: At) {
        match at.element.name {
            Name::Mtable => {
                let rows = Rows {
                    next: at.id + 1,
                    end: self.document.end(at.id),
                    depth: at.depth,
                    single: None,
                };
                self.build_table(at, rows);
            }
            Name::Mtr | Name::Mlabeledtr => {
                let row = RowSource {
                    next: at.id + 1,
                    end: self.document.end(at.id),
                    label: at.element.name == Name::Mlabeledtr,
                    depth: at.depth + 1,
                };
                let rows = Rows {
                    next: 0,
                    end: 0,
                    depth: at.depth,
                    single: Some(row),
                };
                self.build_table(at, rows);
            }
            Name::Mtd => self.row_node(at.id, at.depth, at.slot),
            _ => self.empty_row(at.slot),
        }
    }

    #[allow(
        clippy::too_many_lines,
        reason = "the two passes over the rows share their measurements"
    )]
    fn build_table(&mut self, at: At, rows: Rows) {
        let element = at.element;
        // The first pass measures the grid: rows, columns, and in each
        // column how many cells show something.
        let mut row_count = 0usize;
        self.columns.clear();
        let mut cursor = rows;
        while let Some(mut row) = self.next_row(&mut cursor) {
            row_count += 1;
            if row.label {
                self.take_cell(&mut row);
                row.label = false;
            }
            let mut index = 0usize;
            while let Some(cell) = self.take_cell(&mut row) {
                if self.columns.len() <= index {
                    self.columns.push(ColumnFacts::default());
                }
                if !self.is_blank(cell)
                    && let Some(facts) = self.columns.get_mut(index)
                {
                    facts.filled += 1;
                }
                index += 1;
            }
        }
        let columns = self.columns.len();
        let blank_lead = self
            .columns
            .iter()
            .take_while(|facts| facts.filled == 0)
            .count();

        let texts = Texts {
            input: self.input,
            scratch: self.scratch,
        };
        let attribute = |name| self.document.attribute(element, name, texts);
        let column_align = attribute(Attr::ColumnAlign);
        let column_lines = attribute(Attr::ColumnLines);
        let row_lines = attribute(Attr::RowLines);
        let display = attribute(Attr::DisplayStyle)
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("true"));
        let alternates = columns >= 2
            && list(column_align, Align::Center, align)
                .take(columns)
                .enumerate()
                .all(|(index, a)| {
                    a == if index % 2 == 0 {
                        Align::Right
                    } else {
                        Align::Left
                    }
                });
        let role = if display || alternates {
            TableRole::Equations
        } else {
            TableRole::Matrix
        };
        // An empty column in front of the equations is no part of them,
        // unless it holds the left sides of aligned equations.
        let dropped = if role == TableRole::Equations {
            list(column_align, Align::Center, align)
                .take(blank_lead.min(columns))
                .take_while(|&a| a != Align::Right)
                .count()
        } else {
            0
        };
        let kept = columns - dropped;
        let wanted = kept > 0 && row_count > 0;
        let node = wanted.then(|| {
            let layout = self.tree.add_layout(
                list(column_align, Align::Center, align)
                    .zip(list(column_lines, Line::None, line))
                    .skip(dropped)
                    .take(kept)
                    .enumerate()
                    .map(|(index, (align, line))| Column {
                        align,
                        line_after: if index + 1 == kept { Line::None } else { line },
                    }),
                list(row_lines, Line::None, line).take(row_count - 1),
            );
            self.tree.open(Kind::Table { role, layout })
        });

        let mut cursor = rows;
        while let Some(mut row) = self.next_row(&mut cursor) {
            if row.label
                && let Some(label) = self.take_cell(&mut row)
            {
                self.leave_out_label(label);
            }
            for _ in 0..dropped {
                self.take_cell(&mut row);
            }
            for _ in 0..if wanted { kept } else { 0 } {
                match self.take_cell(&mut row) {
                    Some(cell) => self.cell(cell, row.depth),
                    None => {
                        self.tree.leaf(Kind::Row);
                    }
                }
            }
        }
        match node {
            Some(node) => self.tree.close(node),
            None => self.empty_row(at.slot),
        }
    }

    /// Lowers a cell as a `Row`: the content of an `mtd`, or any other
    /// item standing where a cell belongs.
    fn cell(&mut self, id: u32, depth: u32) {
        let document = self.document;
        let cell = self.open_row(Kind::Row, Slot::Row);
        match document.element(id) {
            Some(element) if element.name == Name::Mtd => {
                self.items(document.children(id), depth, None);
            }
            _ => self.items(std::iter::once(id), depth.saturating_sub(1), None),
        }
        self.close_row(cell);
    }

    /// The next row of a table. Between `mtr` and `mlabeledtr` rows, the
    /// items that follow one another form one row.
    fn next_row(&self, rows: &mut Rows) -> Option<RowSource> {
        if let Some(row) = rows.single.take() {
            return Some(row);
        }
        while rows.next < rows.end {
            let id = rows.next;
            let end = self.document.end(id).max(id + 1);
            match self.document.element(id) {
                Some(element) if matches!(element.name, Name::Mtr | Name::Mlabeledtr) => {
                    rows.next = end;
                    return Some(RowSource {
                        next: id + 1,
                        end,
                        label: element.name == Name::Mlabeledtr,
                        depth: rows.depth + 2,
                    });
                }
                _ if self.is_skipped(id) => rows.next = end,
                _ => {
                    let mut stop = end;
                    while stop < rows.end
                        && !matches!(
                            self.document.element(stop).map(|e| e.name),
                            Some(Name::Mtr | Name::Mlabeledtr)
                        )
                    {
                        stop = self.document.end(stop).max(stop + 1);
                    }
                    rows.next = stop;
                    return Some(RowSource {
                        next: id,
                        end: stop,
                        label: false,
                        depth: rows.depth + 1,
                    });
                }
            }
        }
        None
    }

    /// The next cell of a row, skipping blank text and dropped elements.
    fn take_cell(&self, row: &mut RowSource) -> Option<u32> {
        while row.next < row.end {
            let id = row.next;
            row.next = self.document.end(id).max(id + 1);
            if !self.is_skipped(id) {
                return Some(id);
            }
        }
        None
    }

    /// Whether an item between cells or rows is nothing: whitespace, or
    /// an annotation.
    fn is_skipped(&self, id: u32) -> bool {
        match self.document.item(id) {
            Some(ItemData::Element(element)) => is_dropped(element.name),
            Some(ItemData::Text(text)) => self.texts().get(text.decoded).chars().all(is_whitespace),
            None => true,
        }
    }

    /// Whether a cell holds nothing: no text and no element but the
    /// containers that show nothing of their own.
    fn is_blank(&self, id: u32) -> bool {
        let Some(ItemData::Element(element)) = self.document.item(id) else {
            return false;
        };
        is_container(element.name)
            && self.document.descendants(id).all(|data| match data {
                ItemData::Element(element) => is_container(element.name),
                ItemData::Text(text) => self.texts().get(text.decoded).chars().all(is_whitespace),
            })
    }

    /// Records the characters of the label of a row, which is not
    /// written.
    fn leave_out_label(&mut self, id: u32) {
        let texts = Texts {
            input: self.input,
            scratch: self.scratch,
        };
        let loose = match self.document.item(id) {
            Some(ItemData::Text(text)) => Some(text),
            _ => None,
        };
        for text in loose.into_iter().chain(self.document.texts_inside(id)) {
            for character in texts.get(text.decoded).chars() {
                if !is_whitespace(character) {
                    self.ledger.left_out("table-labels", character);
                }
            }
        }
    }
}

/// Elements that show nothing when they hold nothing.
fn is_container(name: Name) -> bool {
    matches!(
        name,
        Name::Mtd
            | Name::Mrow
            | Name::Mstyle
            | Name::Mpadded
            | Name::Maligngroup
            | Name::Malignmark
    )
}

/// The values of a space-separated list attribute, one for each item
/// asked for: the last value stands for every item beyond the list, and
/// `default` for every item when the attribute is missing.
fn list<'t, T: Copy + 't>(
    value: Option<&'t str>,
    default: T,
    parse: fn(&str) -> T,
) -> impl Iterator<Item = T> + 't {
    let mut words = value.unwrap_or("").split_ascii_whitespace();
    let mut last = default;
    std::iter::from_fn(move || {
        if let Some(word) = words.next() {
            last = parse(word);
        }
        Some(last)
    })
}

fn align(word: &str) -> Align {
    match word {
        "left" => Align::Left,
        "right" => Align::Right,
        _ => Align::Center,
    }
}

fn line(word: &str) -> Line {
    match word {
        "solid" => Line::Solid,
        "dashed" => Line::Dashed,
        _ => Line::None,
    }
}
