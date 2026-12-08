//! Tables: `mtable`, `mtr`, `mlabeledtr`, `mtd`, and the alignment
//! elements `maligngroup` and `malignmark`.
//!
//! A table lowers to a `Table` node whose children are its cells, row by
//! row. Markup that is not well formed still gives a grid: elements
//! directly inside a table form one row between the `mtr` rows, and
//! elements directly inside a row are cells; shorter rows get empty
//! cells.

use super::{At, Lowering, MAX_DEPTH, is_dropped, is_whitespace};
use crate::read::mathml::names::{Attr, Name};
use crate::read::mathml::parse::{Document, Element, ItemData};
use crate::tables;
use crate::tree::{Align, Column, Form, Kind, Line, Slot, TableRole, Texts};

/// What the first pass over a table measures of one column.
#[derive(Clone, Copy, Debug, Default)]
pub struct ColumnFacts {
    /// The number of cells that show something.
    filled: u32,
    /// Of those, the cells whose first item is a relation.
    starting: u32,
    /// Of those, the cells that show nothing but one relation.
    bare: u32,
    /// Whether the column holds only relations and is part of the cell
    /// after it, a relation that stands apart from its right-hand side.
    merge: bool,
    /// The alignments of the cells that show something, as counts of
    /// left, centre and right.
    own: [u32; 3],
    /// The same for every cell of the column.
    all: [u32; 3],
    /// The cells that show something, and all cells, whose alignment is
    /// the table's.
    deferred: u32,
    deferred_all: u32,
    /// The alignment the table gives them: that of the column of its
    /// `columnalign` list that the column is when the table has no padding
    /// columns, and `literal` that of its place in the markup.
    default: Align,
    literal: Align,
    /// Whether the table has this column.
    keep: bool,
    /// The side of the lines that a blank column is the empty one of.
    side: Option<Align>,
    /// The cells that end their row and are a number in parentheses.
    numbers: u32,
    /// Whether the column holds the numbers of the lines, the labels of
    /// the rows.
    label: bool,
}

impl ColumnFacts {
    /// The alignment of the column in a table of equations, where an
    /// empty side of the lines has the alignment of its side.
    fn in_equations(&self) -> Align {
        self.side.unwrap_or_else(|| self.decided())
    }

    /// The alignment of the column: the one most of its cells have,
    /// counting the cells that show something, or every cell when none
    /// does. Centre when the leaders tie.
    fn decided(&self) -> Align {
        let (mut counts, deferred) = if self.filled > 0 {
            (self.own, self.deferred)
        } else {
            (self.all, self.deferred_all)
        };
        tally(&mut counts, self.default, deferred);
        let [left, centre, right] = counts;
        if left > centre && left > right {
            Align::Left
        } else if right > centre && right > left {
            Align::Right
        } else {
            Align::Center
        }
    }
}

/// The rows of a table, counted by the first pass.
#[derive(Default)]
struct RowsSeen {
    count: usize,
    /// Rows with a cell that shows something.
    filled: usize,
    /// Rows with a cell that has a relation at its top level.
    holding: usize,
    /// Whether the first row that shows something has one.
    first_holds: bool,
    /// Rows of `mlabeledtr` that have a label.
    labelled: usize,
}

/// What the measures decide about a table.
struct Shape {
    role: TableRole,
    /// Whether the columns are pairs of a left-hand side and a relation
    /// with its right-hand side, which align right and left.
    pairs: bool,
}

impl Shape {
    /// The alignment of the kept column at `position`.
    fn alignment(&self, facts: &ColumnFacts, position: usize) -> Align {
        match (self.pairs, position % 2) {
            (true, 0) if facts.in_equations() == Align::Center => Align::Right,
            (true, _) if facts.in_equations() == Align::Center => Align::Left,
            _ if self.role == TableRole::Equations => facts.in_equations(),
            _ => facts.decided(),
        }
    }
}

/// What a cell shows.
#[derive(Default)]
struct Scan {
    /// The first thing it shows.
    first: First,
    /// Whether it shows a relation at its top level.
    holds: bool,
    /// How many things it shows.
    shown: u32,
}

/// The first thing a cell shows.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum First {
    #[default]
    Nothing,
    /// Space, which does not decide where the cell starts.
    Space,
    Relation,
    Other,
}

impl Scan {
    fn show(&mut self, relation: bool) {
        self.shown += 1;
        if matches!(self.first, First::Nothing | First::Space) {
            self.first = if relation {
                First::Relation
            } else {
                First::Other
            };
        }
        self.holds |= relation;
    }

    /// A space shows, and does not change where the cell starts.
    fn space(&mut self) {
        if self.first == First::Nothing {
            self.first = First::Space;
        }
    }

    fn shows(&self) -> bool {
        self.first != First::Nothing
    }

    fn starts(&self) -> bool {
        self.first == First::Relation
    }

    /// Whether it shows one relation and nothing else.
    fn is_bare(&self) -> bool {
        self.first == First::Relation && self.shown == 1
    }
}

/// The words of a space-separated list attribute: the last one repeats.
struct Words<'t> {
    words: Option<std::str::SplitAsciiWhitespace<'t>>,
    last: Option<&'t str>,
}

impl<'t> Words<'t> {
    fn new(value: Option<&'t str>) -> Self {
        Self {
            words: value.map(str::split_ascii_whitespace),
            last: None,
        }
    }

    /// The word for the next item, none when there is no list.
    fn next(&mut self) -> Option<&'t str> {
        if let Some(word) = self.words.as_mut()?.next() {
            self.last = Some(word);
        }
        self.last
    }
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
    /// The element of the row, when the row is one.
    element: Option<u32>,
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
                    element: Some(at.id),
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

    fn build_table(&mut self, at: At, rows: Rows) {
        let element = at.element;
        // The facts of this table's columns follow those of the tables
        // around it, which are still being lowered.
        let base = self.columns.len();
        let rows_seen = self.measure(element, rows);
        let display = {
            let texts = Texts {
                input: self.input,
                scratch: self.scratch,
            };
            self.document
                .attribute(element, Attr::DisplayStyle, texts)
                .map(|value| value.trim().eq_ignore_ascii_case("true"))
        };
        let shape = self.shape(element, base, &rows_seen, display);
        let label_column = self.columns.iter().skip(base).position(|c| c.label);
        let labelled = self.labels && (rows_seen.labelled > 0 || label_column.is_some());
        if labelled && !self.columns.iter().skip(base).any(|c| c.keep) {
            // The labels stand beside an empty column.
            self.set_keep(base, true);
        }
        // A labelled line of equations is one cell, the line, as a table
        // of one line without a label is the line itself.
        let one_line = labelled && shape.role == TableRole::Equations && rows_seen.count == 1;
        if one_line {
            let first = self.columns.iter().skip(base).position(|c| c.keep);
            for (index, facts) in self.columns.iter_mut().skip(base).enumerate() {
                facts.keep = Some(index) == first;
            }
        }
        let kept = self.columns.iter().skip(base).filter(|c| c.keep).count();
        let wanted = kept > 0 && rows_seen.count > 0;
        let texts = Texts {
            input: self.input,
            scratch: self.scratch,
        };
        let column_lines = self.document.attribute(element, Attr::ColumnLines, texts);
        let row_lines = self.document.attribute(element, Attr::RowLines, texts);
        let node = wanted.then(|| {
            let mut lines = list(column_lines, Line::None, line);
            let mut position = 0;
            let layout = self.tree.add_layout(
                self.columns.iter().skip(base).filter_map(|facts| {
                    let line_after = lines.next().unwrap_or(Line::None);
                    facts.keep.then(|| {
                        position += 1;
                        Column {
                            align: shape.alignment(facts, position - 1),
                            line_after: if position == kept {
                                Line::None
                            } else {
                                line_after
                            },
                        }
                    })
                }),
                list(row_lines, Line::None, line).take(rows_seen.count - 1),
            );
            self.tree.open(Kind::Table {
                role: shape.role,
                layout,
                labelled,
            })
        });

        let mut cursor = rows;
        while let Some(mut row) = self.next_row(&mut cursor) {
            let numbers = self.row_label(&mut row, label_column, labelled && wanted);
            if one_line {
                self.line_cell(row, numbers);
                continue;
            }
            let mut relation = None;
            for index in 0..if wanted { self.columns.len() - base } else { 0 } {
                let cell = self.take_cell(&mut row);
                let facts = self.columns.get(base + index).copied();
                if facts.is_some_and(|facts| facts.merge) {
                    relation = cell;
                    continue;
                }
                if !facts.is_some_and(|facts| facts.keep) {
                    continue;
                }
                match (relation.take(), cell) {
                    (None, Some(cell)) => self.cell(cell, row.depth),
                    (Some(relation), cell) => self.merged_cell(relation, cell, row.depth),
                    (None, None) => {
                        self.tree.leaf(Kind::Row);
                    }
                }
            }
        }
        self.columns.truncate(base);
        match node {
            Some(node) => {
                self.tree.close(node);
                let texts = Texts {
                    input: self.input,
                    scratch: self.scratch,
                };
                self.tree.drop_blank_labels(node, texts);
            }
            None => self.empty_row(at.slot),
        }
    }

    /// Takes the label off a row, an `mlabeledtr` label or the cell of
    /// the column of line numbers `label_column`, and lowers it as the
    /// first child of the row when the table is `labelled`; otherwise
    /// leaves it out. Returns the cell of the column of line numbers.
    fn row_label(
        &mut self,
        row: &mut RowSource,
        label_column: Option<usize>,
        labelled: bool,
    ) -> Option<u32> {
        let own = self.take_label(row);
        let numbers = label_column.and_then(|index| self.cell_at(*row, index));
        match own.or(numbers) {
            Some(label) if labelled => self.cell(label, row.depth),
            None if labelled => {
                self.tree.leaf(Kind::Row);
            }
            Some(label) => self.leave_out_label(label),
            None => {}
        }
        numbers
    }

    /// The first pass over the rows of a table: its row and column
    /// counts, and for each column what its cells show and how they are
    /// aligned. The facts of the columns are appended to `self.columns`.
    fn measure(&mut self, table: Element, rows: Rows) -> RowsSeen {
        let mut seen = RowsSeen::default();
        let base = self.columns.len();
        let table_align = {
            let texts = Texts {
                input: self.input,
                scratch: self.scratch,
            };
            self.document.attribute(table, Attr::ColumnAlign, texts)
        };
        let mut cursor = rows;
        while let Some(mut row) = self.next_row(&mut cursor) {
            seen.count += 1;
            seen.labelled += usize::from(self.take_label(&mut row).is_some());
            let texts = Texts {
                input: self.input,
                scratch: self.scratch,
            };
            let row_element = row.element.and_then(|id| self.document.element(id));
            let row_align = row_element
                .and_then(|element| self.document.attribute(element, Attr::ColumnAlign, texts));
            let row_class = row_element.and_then(|element| self.class_align(element));
            let mut table_words = Words::new(table_align);
            let mut row_words = Words::new(row_align);
            let (mut shows, mut holds) = (false, false);
            let mut index = 0usize;
            while let Some(cell) = self.take_cell(&mut row) {
                let own = self
                    .document
                    .element(cell)
                    .filter(|element| element.name == Name::Mtd)
                    .and_then(|element| {
                        self.document
                            .attribute(element, Attr::ColumnAlign, texts)
                            .and_then(|value| value.split_ascii_whitespace().next())
                            .map(align)
                            .or_else(|| self.class_align(element))
                    });
                let from_row = row_words.next().map(align).or(row_class);
                let from_table = table_words.next().map_or(Align::Center, align);
                let explicit = own.or(from_row);
                let mut scan = Scan::default();
                self.scan(cell, &mut scan, 0);
                let last = {
                    let mut probe = row;
                    self.take_cell(&mut probe).is_none()
                };
                let numbered = last && scan.shows() && self.is_line_number(cell);
                if self.columns.len() <= base + index {
                    self.columns.push(ColumnFacts {
                        default: from_table,
                        literal: from_table,
                        ..ColumnFacts::default()
                    });
                }
                if let Some(facts) = self.columns.get_mut(base + index) {
                    match explicit {
                        Some(align) => tally(&mut facts.all, align, 1),
                        None => facts.deferred_all += 1,
                    }
                    if scan.shows() {
                        facts.filled += 1;
                        facts.numbers += u32::from(numbered);
                        match explicit {
                            Some(align) => tally(&mut facts.own, align, 1),
                            None => facts.deferred += 1,
                        }
                        facts.starting += u32::from(scan.starts());
                        facts.bare += u32::from(scan.is_bare());
                        shows = true;
                        holds |= scan.holds;
                    }
                }
                index += 1;
            }
            if shows && seen.filled == 0 {
                seen.first_holds = holds;
            }
            seen.filled += usize::from(shows);
            seen.holding += usize::from(holds);
        }
        seen
    }

    /// Decides which columns the table keeps and whether it is a table
    /// of equations, from the measures of its columns.
    fn shape(
        &mut self,
        table: Element,
        base: usize,
        seen: &RowsSeen,
        display: Option<bool>,
    ) -> Shape {
        self.drop_padding(base);
        let stated = self.states_equation_columns(table, base);
        if stated {
            // A table that states right and left in turn for each of its
            // columns, as lines of equations align, has no padding to
            // drop.
            for facts in self.columns.iter_mut().skip(base) {
                facts.keep = true;
            }
        }
        self.merge_relations(base);
        // The columns alternate right and left as they stand, or once the
        // padding is gone.
        let every = self.columns.len() - base;
        let stand = every >= 2
            && self
                .columns
                .iter()
                .skip(base)
                .enumerate()
                .all(|(index, facts)| facts.decided() == side_of(index));
        self.reindex(table, base);
        if stated {
            // Its blank columns are empty sides of the lines.
            for facts in self.columns.iter_mut().skip(base) {
                if facts.filled == 0 {
                    facts.side = Some(facts.default);
                }
            }
        }
        let mut shape = self.classify(base, seen, display, stand);
        // The last column of a table of equations that holds nothing but
        // the numbers of the lines, in parentheses, is their label.
        let numbers = self
            .columns
            .iter()
            .skip(base)
            .rposition(|facts| facts.keep)
            .map(|index| base + index)
            .filter(|&index| {
                seen.labelled == 0
                    && self
                        .columns
                        .get(index)
                        .is_some_and(|facts| facts.filled > 0 && facts.numbers == facts.filled)
            });
        if let Some(index) = numbers {
            self.set_keep(index, false);
            self.reindex(table, base);
            let without = self.classify(base, seen, display, stand);
            if without.role == TableRole::Equations {
                shape = without;
                if let Some(facts) = self.columns.get_mut(index) {
                    facts.label = true;
                }
            } else {
                self.set_keep(index, true);
            }
        }
        if shape.role == TableRole::Matrix {
            for facts in self.columns.iter_mut().skip(base) {
                facts.keep = true;
                facts.merge = false;
                facts.label = false;
                facts.default = facts.literal;
            }
        }
        shape
    }

    /// Marks a column that holds relations only, between a column that is
    /// kept before it and one after it, as part of the cell after it:
    /// `x ≤ & y` written with the relation in a cell of its own is the
    /// line `x & ≤ y`. The cell after it then starts with the relation.
    fn merge_relations(&mut self, base: usize) {
        let mut before = false;
        for index in base..self.columns.len() {
            let Some(facts) = self.columns.get(index).copied() else {
                break;
            };
            if !facts.keep {
                continue;
            }
            let after = self
                .columns
                .iter()
                .skip(index + 1)
                .position(|next| next.keep)
                .map(|offset| index + 1 + offset);
            let merges = before && facts.filled > 0 && facts.bare == facts.filled;
            if let (true, Some(after)) = (merges, after) {
                if let Some(next) = self.columns.get_mut(after) {
                    next.starting = facts.filled;
                    next.filled = next.filled.max(facts.filled);
                }
                if let Some(this) = self.columns.get_mut(index) {
                    this.keep = false;
                    this.merge = true;
                }
                before = false;
            } else {
                before = true;
            }
        }
    }

    /// Gives the columns that the table keeps the alignments of the
    /// `columnalign` list of the table in order, as the columns of lines
    /// without their padding are.
    fn reindex(&mut self, table: Element, base: usize) {
        let texts = Texts {
            input: self.input,
            scratch: self.scratch,
        };
        let mut words = Words::new(self.document.attribute(table, Attr::ColumnAlign, texts));
        for facts in self.columns.iter_mut().skip(base).filter(|c| c.keep) {
            facts.default = words.next().map_or(Align::Center, align);
        }
    }

    /// Whether the `columnalign` list of the table states right and left
    /// in turn, one for each of its columns, which are more than one.
    fn states_equation_columns(&self, table: Element, base: usize) -> bool {
        let every = self.columns.len() - base;
        let texts = Texts {
            input: self.input,
            scratch: self.scratch,
        };
        every >= 2
            && self
                .document
                .attribute(table, Attr::ColumnAlign, texts)
                .is_some_and(|list| {
                    let mut count = 0;
                    list.split_ascii_whitespace().all(|word| {
                        count += 1;
                        word == if count % 2 == 1 { "right" } else { "left" }
                    }) && count == every
                })
    }

    fn set_keep(&mut self, index: usize, keep: bool) {
        if let Some(facts) = self.columns.get_mut(index) {
            facts.keep = keep;
        }
    }

    /// Marks the blank columns of the table that are padding. A blank
    /// column is padding, except an empty side of the lines. In the
    /// place of a left-hand side, which is right-aligned, a blank column
    /// is one when it directly precedes a column whose cells that show
    /// something all start with a relation, or the only column that
    /// shows anything when that is left-aligned. In the place of a
    /// right-hand side, which is left-aligned, it is one when the column
    /// that follows shows something that does not start with a relation:
    /// the next left-hand side.
    fn drop_padding(&mut self, base: usize) {
        let shown = self
            .columns
            .iter()
            .skip(base)
            .filter(|c| c.filled > 0)
            .count();
        let mut kept = 0;
        for index in base..self.columns.len() {
            let next = self.columns.get(index + 1).copied();
            let Some(facts) = self.columns.get_mut(index) else {
                break;
            };
            let relation_next = next.is_some_and(|n| n.filled > 0 && n.starting == n.filled);
            facts.side = (facts.filled == 0)
                .then(|| match (kept % 2 == 0, next) {
                    (true, Some(next))
                        if next.filled > 0
                            && (relation_next || (shown == 1 && next.decided() == Align::Left)) =>
                    {
                        Some(Align::Right)
                    }
                    (false, Some(next)) if next.filled > 0 && !relation_next => Some(Align::Left),
                    _ => None,
                })
                .flatten();
            facts.keep = facts.filled > 0 || facts.side.is_some();
            kept += usize::from(facts.keep);
        }
    }

    /// The role of the table when it has the columns now kept, and
    /// whether they are lines of equations that align right and left in
    /// turn.
    fn classify(&self, base: usize, seen: &RowsSeen, display: Option<bool>, stand: bool) -> Shape {
        let kept = self.columns.iter().skip(base).filter(|c| c.keep).count();
        let (mut alternates, mut paired, mut odd_filled) = (kept >= 2, kept >= 2, false);
        for (position, facts) in self
            .columns
            .iter()
            .skip(base)
            .filter(|c| c.keep)
            .enumerate()
        {
            alternates &= facts.in_equations() == side_of(position);
            if position % 2 == 1 {
                paired &= facts.starting == facts.filled;
                odd_filled |= facts.filled > 0;
            }
        }
        let lines = seen.filled >= 2
            && if kept == 1 {
                seen.holding - usize::from(seen.first_holds) + 1 >= seen.filled
            } else {
                paired && odd_filled && kept % 2 == 0
            };
        alternates |= stand;
        // Rows that carry labels are numbered equations. A table that
        // sets its cells in display style holds equations, and one that
        // states it does not, without labels, is a matrix.
        let equations = seen.labelled > 0 || display.unwrap_or(alternates || lines);
        Shape {
            role: if equations {
                TableRole::Equations
            } else {
                TableRole::Matrix
            },
            pairs: lines && display != Some(true) && !alternates && kept % 2 == 0,
        }
    }

    /// The alignment a class of the element names, as `ltx_align_left`
    /// and `tml-right` do, or an `-align-l` or `-columnalign-r` suffix.
    fn class_align(&self, element: Element) -> Option<Align> {
        let texts = Texts {
            input: self.input,
            scratch: self.scratch,
        };
        self.document
            .attribute(element, Attr::Class, texts)?
            .split_ascii_whitespace()
            .find_map(class_alignment)
    }

    /// Whether the text of a cell is a number in parentheses, as the
    /// number of an equation is: `(1)` or `(2.3)`.
    fn is_line_number(&self, id: u32) -> bool {
        let texts = self.texts();
        let chars = self
            .document
            .texts_inside(id)
            .flat_map(|text| texts.get(text.decoded).chars())
            .filter(|&c| !c.is_whitespace());
        // The state: 0 before the opening parenthesis, 1 inside, 2 after
        // the closing one, 3 for text that is no number.
        let (state, digits) = chars.fold((0, 0), |(state, digits), c| match (state, c) {
            (0, '(') => (1, 0),
            (1, ')') => (2, digits),
            (1, '0'..='9' | '.' | '-') => (1, digits + 1),
            _ => (3, digits),
        });
        state == 2 && digits > 0
    }

    /// What a cell shows, looking through the elements that show nothing
    /// of their own.
    fn scan(&self, id: u32, scan: &mut Scan, depth: u32) {
        match self.document.item(id) {
            Some(ItemData::Text(text)) => {
                if !self.texts().get(text.decoded).chars().all(is_whitespace) {
                    scan.show(false);
                }
            }
            Some(ItemData::Element(element)) if is_dropped(element.name) => {}
            Some(ItemData::Element(element)) if depth < MAX_DEPTH && is_container(element.name) => {
                for child in self.document.children(id) {
                    self.scan(child, scan, depth + 1);
                }
            }
            Some(ItemData::Element(element)) if element.name.is_token() => {
                let mut texts = self.document.texts_inside(id);
                let text = texts
                    .next()
                    .map_or("", |text| self.texts().get(text.decoded));
                let text = text.trim_matches(is_whitespace);
                let spaces = text.chars().all(char::is_whitespace);
                if element.name == Name::Mspace || (spaces && !text.is_empty()) {
                    scan.space();
                } else if element.name == Name::Mo {
                    if !text.is_empty() && !tables::is_invisible_operator(text) {
                        scan.show(is_relation(text));
                    }
                } else if texts.next().is_some() || !text.is_empty() {
                    scan.show(false);
                }
            }
            Some(ItemData::Element(_)) => scan.show(false),
            None => {}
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

    /// Lowers the cell `relation` and the cell `cell` after it as one
    /// `Row`.
    fn merged_cell(&mut self, relation: u32, cell: Option<u32>, depth: u32) {
        let document = self.document;
        let row = self.open_row(Kind::Row, Slot::Row);
        self.items(
            cell_items(document, relation)
                .chain(cell.into_iter().flat_map(|cell| cell_items(document, cell))),
            depth,
            None,
        );
        self.close_row(row);
    }

    /// Lowers the cells of `row` but the cell `label` as one `Row`: the
    /// line that a labelled table of one row holds.
    fn line_cell(&mut self, row: RowSource, label: Option<u32>) {
        let document = self.document;
        let line = self.open_row(Kind::Row, Slot::Row);
        let cells = std::iter::successors(Some(row.next), |&id| Some(document.end(id).max(id + 1)))
            .take_while(|&id| id < row.end)
            .filter(|&id| Some(id) != label);
        self.items(
            cells.flat_map(|cell| cell_items(document, cell)),
            row.depth,
            None,
        );
        self.close_row(line);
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
                        element: Some(id),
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
                        element: None,
                    });
                }
            }
        }
        None
    }

    /// The label of a labelled row, taken off the row: the first item of
    /// an `mlabeledtr`, or the last cell when its intent has the
    /// property `:equation-label`, when another item stays. A row of one
    /// item shows it.
    fn take_label(&self, row: &mut RowSource) -> Option<u32> {
        if !std::mem::take(&mut row.label) {
            return self.take_intent_label(row);
        }
        let mut after = *row;
        let label = self.take_cell(&mut after)?;
        let mut probe = after;
        self.take_cell(&mut probe)?;
        *row = after;
        Some(label)
    }

    /// The last cell of a row of several when its intent marks it as the
    /// equation label, taken off the row.
    fn take_intent_label(&self, row: &mut RowSource) -> Option<u32> {
        row.element?;
        let mut probe = *row;
        let first = self.take_cell(&mut probe)?;
        let mut last = first;
        while let Some(cell) = self.take_cell(&mut probe) {
            last = cell;
        }
        let element = self.document.element(last).filter(|_| last != first)?;
        let intent = self
            .document
            .attribute(element, Attr::Intent, self.texts())?;
        let head = intent.split('(').next().unwrap_or_default();
        (element.name == Name::Mtd && head.contains(":equation-label")).then(|| {
            row.end = last;
            last
        })
    }

    /// The cell of a row at the position `index`, if the row has one.
    fn cell_at(&self, mut row: RowSource, index: usize) -> Option<u32> {
        for _ in 0..index {
            self.take_cell(&mut row)?;
        }
        self.take_cell(&mut row)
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

    /// Records the characters of the label of a row, which the options
    /// leave out.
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

/// The items that the cell `id` adds to a row: the content of an `mtd`,
/// or the item itself when it stands where a cell belongs.
fn cell_items(document: &Document, id: u32) -> impl Iterator<Item = u32> + '_ {
    let content = document
        .element(id)
        .is_some_and(|element| element.name == Name::Mtd);
    document
        .children(id)
        .filter(move |_| content)
        .chain(std::iter::once(id).filter(move |_| !content))
}

/// Elements that show nothing when they hold nothing.
fn is_container(name: Name) -> bool {
    matches!(
        name,
        Name::Mtd
            | Name::Mrow
            | Name::Mstyle
            | Name::Mpadded
            | Name::Mphantom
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

/// Whether an operator is a relation: the dictionary lists it with the
/// space of a relation on both sides.
fn is_relation(text: &str) -> bool {
    tables::operator(text, Form::Infix)
        .is_some_and(|entry| entry.space_before == 5 && entry.space_after == 5)
}

/// The alignment a class name gives: its last word is `left`, `right`
/// or `center`, or `l`, `r` or `c` after `align` or `columnalign`, the
/// words being separated by `-` or `_`. A border is no alignment.
fn class_alignment(class: &str) -> Option<Align> {
    let mut words = class.rsplit(['-', '_']);
    let last = words.next()?;
    let before = words.next().unwrap_or("");
    let is = |word: &str, other: &str| word.eq_ignore_ascii_case(other);
    let full = [
        ("left", Align::Left),
        ("right", Align::Right),
        ("center", Align::Center),
        ("centre", Align::Center),
    ];
    let short = [
        ("l", Align::Left),
        ("r", Align::Right),
        ("c", Align::Center),
    ];
    if let Some(&(_, found)) = full.iter().find(|(name, _)| is(last, name)) {
        return (!is(before, "border")).then_some(found);
    }
    if is(before, "align") || is(before, "columnalign") {
        return short
            .iter()
            .find(|(name, _)| is(last, name))
            .map(|&(_, found)| found);
    }
    None
}

/// Counts `cells` cells of the alignment `align` in `counts`: left,
/// centre and right.
fn tally(counts: &mut [u32; 3], align: Align, cells: u32) {
    let [left, centre, right] = counts;
    match align {
        Align::Left => *left += cells,
        Align::Center => *centre += cells,
        Align::Right => *right += cells,
    }
}

/// The alignment of the column at a position of lines of equations:
/// left-hand sides align right and right-hand sides left.
fn side_of(position: usize) -> Align {
    if position.is_multiple_of(2) {
        Align::Right
    } else {
        Align::Left
    }
}
