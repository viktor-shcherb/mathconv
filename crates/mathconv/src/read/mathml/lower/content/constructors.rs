//! Constructors: `interval`, `set`, `list`, `vector`, `matrix`,
//! `piecewise` and `lambda`.

use super::{OPERAND_LEVELS, Place, bound_variables, child_of_kind, content_of};
use crate::read::mathml::lower::{At, Lowering};
use crate::read::mathml::names::{Attr, Content};
use crate::tree::{Align, Column, Kind, Line, Slot, TableRole};

/// The delimiters of each value of the `closure` of an interval; an
/// interval is closed by default.
const CLOSED: (&str, &str, &str) = ("closed", "[", "]");

const CLOSURES: [(&str, &str, &str); 4] = [
    CLOSED,
    ("open", "(", ")"),
    ("open-closed", "(", "]"),
    ("closed-open", "[", ")"),
];

impl Lowering<'_> {
    /// An `interval` is its two ends between the delimiters of its
    /// `closure`: `[a, b]`, `(a, b]`.
    pub(super) fn interval(&mut self, at: At) {
        let closure = self
            .document
            .attribute(at.element, Attr::Closure, self.texts())
            .map(str::trim);
        let (_, open, close) = CLOSURES
            .iter()
            .find(|(name, ..)| closure.is_some_and(|value| value.eq_ignore_ascii_case(name)))
            .copied()
            .unwrap_or(CLOSED);
        let items = self.operands_of(at.id);
        if items.count(self) != 2 {
            self.child_count(at.element);
        }
        self.fenced_list(at.slot, open, close, items, at.depth + OPERAND_LEVELS);
    }

    /// A `set` or a `list` is its items between its delimiters,
    /// `\{a, b\}` or `(a, b)`, or with bound variables, the expression
    /// or the variable and its condition: `\{x \mid x < 5\}`.
    pub(super) fn collection(&mut self, at: At, open: &str, close: &str) {
        let depth = at.depth + OPERAND_LEVELS;
        let document = self.document;
        let condition = child_of_kind(document, at.id, Content::Condition)
            .or_else(|| child_of_kind(document, at.id, Content::DomainOfApplication));
        let variable = bound_variables(document, at.id).next();
        let items = self.operands_of(at.id);
        if variable.is_none() && condition.is_none() {
            self.fenced_list(at.slot, open, close, items, depth);
            return;
        }
        self.fenced_by(at.slot, open, close, |this| {
            if items.count(this) > 0 {
                this.list(items, depth, ",");
            } else if let Some(variable) = variable {
                this.qualifier_content(Some(variable), depth, Slot::Item);
            }
            if let Some(condition) = condition {
                this.put_operator("|");
                this.qualifier_content(Some(condition), depth, Slot::Item);
            }
        });
    }

    /// A `vector` is a column of its items in parentheses.
    pub(super) fn vector(&mut self, at: At) {
        let depth = at.depth + OPERAND_LEVELS;
        let mut items = self.operands_of(at.id);
        let rows = items.count(self);
        self.fenced_by(at.slot, "(", ")", |this| {
            if rows == 0 {
                return;
            }
            let layout = this.tree.add_layout(
                [Column {
                    align: Align::Center,
                    line_after: Line::None,
                }],
                (1..rows).map(|_| Line::None),
            );
            let table = this.tree.open(Kind::Table {
                role: TableRole::Matrix,
                layout,
                labelled: false,
            });
            while let Some(item) = items.next(this) {
                let cell = this.open_row(Kind::Row, Slot::Row);
                this.argument(item, depth, Slot::Item, Place::OPEN);
                this.close_content_row(cell);
            }
            this.tree.close(table);
        });
    }

    /// A `matrix` is a grid of its `matrixrow` children in parentheses;
    /// a `matrixrow` alone is a matrix of one row. Any other child is a
    /// row of one cell, and short rows get empty cells.
    pub(super) fn matrix(&mut self, at: At) {
        let depth = at.depth + OPERAND_LEVELS;
        let single = content_of(self.document, at.id) == Some(Content::MatrixRow);
        let mut rows = 0;
        let mut columns = 0;
        let mut cursor = self.operands_of(at.id);
        if single {
            rows = 1;
            columns = cursor.count(self);
        } else {
            while let Some(row) = cursor.next(self) {
                rows += 1;
                columns = columns.max(self.row_width(row));
            }
        }
        self.fenced_by(at.slot, "(", ")", |this| {
            if rows == 0 || columns == 0 {
                return;
            }
            let layout = this.tree.add_layout(
                (0..columns).map(|_| Column {
                    align: Align::Center,
                    line_after: Line::None,
                }),
                (1..rows).map(|_| Line::None),
            );
            let table = this.tree.open(Kind::Table {
                role: TableRole::Matrix,
                layout,
                labelled: false,
            });
            if single {
                this.matrix_row(at.id, columns, depth);
            } else {
                let mut cursor = this.operands_of(at.id);
                while let Some(row) = cursor.next(this) {
                    if content_of(this.document, row) == Some(Content::MatrixRow) {
                        this.matrix_row(row, columns, depth + OPERAND_LEVELS);
                    } else {
                        this.table_cell(Some(row), depth);
                        for _ in 1..columns {
                            this.table_cell(None, depth);
                        }
                    }
                }
            }
            this.tree.close(table);
        });
    }

    /// The number of cells of a row of a matrix.
    fn row_width(&self, row: u32) -> usize {
        if content_of(self.document, row) == Some(Content::MatrixRow) {
            self.operands_of(row).count(self)
        } else {
            1
        }
    }

    /// Writes the cells of a `matrixrow`, padded to `columns`.
    fn matrix_row(&mut self, row: u32, columns: usize, depth: u32) {
        let mut cells = self.operands_of(row);
        let mut written = 0;
        while let Some(cell) = cells.next(self) {
            self.table_cell(Some(cell), depth);
            written += 1;
        }
        for _ in written..columns {
            self.table_cell(None, depth);
        }
    }

    /// Writes one cell of a table: a row holding the argument, or empty.
    fn table_cell(&mut self, content: Option<u32>, depth: u32) {
        let cell = self.open_row(Kind::Row, Slot::Row);
        if let Some(content) = content {
            self.argument(content, depth, Slot::Item, Place::OPEN);
        }
        self.close_content_row(cell);
    }

    /// A `piecewise` is a brace before a table of two columns: each
    /// `piece` gives its value and "if" with its condition, and
    /// `otherwise` its value and "otherwise".
    pub(super) fn piecewise(&mut self, at: At) {
        let depth = at.depth + OPERAND_LEVELS;
        let mut rows = 0;
        let mut cursor = self.operands_of(at.id);
        while cursor.next(self).is_some() {
            rows += 1;
        }
        self.fenced_by(at.slot, "{", "", |this| {
            if rows == 0 {
                return;
            }
            let left = Column {
                align: Align::Left,
                line_after: Line::None,
            };
            let layout = this
                .tree
                .add_layout([left, left], (1..rows).map(|_| Line::None));
            let table = this.tree.open(Kind::Table {
                role: TableRole::Matrix,
                layout,
                labelled: false,
            });
            let mut cursor = this.operands_of(at.id);
            while let Some(row) = cursor.next(this) {
                this.piece(row, depth);
            }
            this.tree.close(table);
        });
    }

    /// Writes the two cells of a `piece` or of `otherwise`; any other
    /// child of a `piecewise` is a value without a condition.
    fn piece(&mut self, row: u32, depth: u32) {
        let inner = depth + OPERAND_LEVELS;
        let content = content_of(self.document, row);
        let Some(element) = self.document.element(row) else {
            self.table_cell(Some(row), depth);
            self.table_cell(None, depth);
            return;
        };
        match content {
            Some(Content::Piece) => {
                let mut parts = self.operands_of(row);
                let count = parts.count(self);
                if count != 2 {
                    self.child_count(element);
                }
                let value = parts.next(self);
                self.table_cell(value, inner);
                let cell = self.open_row(Kind::Row, Slot::Row);
                if parts.count(self) > 0 {
                    self.put_text("if ");
                    self.list(parts, inner, "");
                }
                self.close_content_row(cell);
            }
            Some(Content::Otherwise) => {
                let mut parts = self.operands_of(row);
                if parts.count(self) != 1 {
                    self.child_count(element);
                }
                let value = parts.next(self);
                self.table_cell(value, inner);
                let cell = self.open_row(Kind::Row, Slot::Row);
                self.put_text("otherwise");
                self.list(parts, inner, "");
                self.close_content_row(cell);
            }
            _ => {
                self.child_count(element);
                self.table_cell(Some(row), depth);
                self.table_cell(None, depth);
            }
        }
    }

    /// A `lambda` is its bound variables mapped to its expression:
    /// `x \mapsto x^2`, `(x, y) \mapsto x + y`. A `domainofapplication`
    /// follows the variables after `∈`.
    pub(super) fn lambda(&mut self, at: At) {
        let depth = at.depth + OPERAND_LEVELS;
        let document = self.document;
        let count = bound_variables(document, at.id).count();
        let domain = child_of_kind(document, at.id, Content::DomainOfApplication);
        let row = self.open_content_row(at.slot);
        let variables = |this: &mut Self| {
            for (index, variable) in bound_variables(document, at.id).enumerate() {
                if index > 0 {
                    this.put_operator(",");
                }
                this.qualifier_content(Some(variable), depth, Slot::Item);
            }
        };
        if count > 1 {
            self.fenced_by(Slot::Item, "(", ")", variables);
        } else {
            variables(self);
        }
        if let Some(domain) = domain {
            self.put_operator("\u{2208}");
            self.qualifier_content(Some(domain), depth, Slot::Item);
        }
        if count > 0 || domain.is_some() {
            self.put_operator("\u{21a6}");
        }
        let body = self.operands_of(at.id);
        self.list(body, depth, ",");
        for child in document.children(at.id) {
            if super::is_qualifier(document, child)
                && !matches!(
                    content_of(document, child),
                    Some(Content::Bvar | Content::DomainOfApplication)
                )
            {
                self.element(child, depth, crate::tree::Position::ALONE, Slot::Item);
            }
        }
        self.close_content_row(row);
    }
}
