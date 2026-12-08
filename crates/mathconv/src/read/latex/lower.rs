//! Lowering: the LaTeX tree into the math tree.
//!
//! Rows come out flat, as the rule that flattens rows leaves them: a list
//! that stands as an item of another list adds its items to that row, and
//! a list of one item in a place where any node may stand is that item.
//! The operators of each row take the forms their positions give them.

use super::commands::Side;
use super::syntax::{Limits, NONE, Syn, SynId, Syntax, TableKind};
use crate::ledger::Ledger;
use crate::read::Build;
use crate::tables;
use crate::tree::{
    Align, Class, Column, Dimensions, Form, Kind, Line, MathStyle, NodeId, Notation, Notations,
    Operator, OperatorProperties, Slot, Stated, Style, TableRole, TextRef, Texts, Token, Tree,
    UnderOver, Variant, Verbatim, VerbatimForm, append_text,
};

/// Lowers the LaTeX tree through `build`. Rows of tables keep their
/// labels when `labels` says so.
pub fn lower(input: &str, syntax: &Syntax, build: Build<'_>, labels: bool, display: bool) {
    let Build {
        tree,
        scratch,
        fallbacks: _,
        ledger,
    } = build;
    let mut lowering = Lowering {
        input,
        syntax,
        tree,
        scratch,
        ledger,
        labels,
        variant: None,
        math_style: if display {
            MathStyle::Display
        } else {
            MathStyle::Text
        },
    };
    lowering.root(syntax.root);
}

struct Lowering<'a> {
    input: &'a str,
    syntax: &'a Syntax,
    tree: &'a mut Tree,
    scratch: &'a mut String,
    ledger: &'a mut Ledger,
    labels: bool,
    /// The letter style that a font command sets for the letters inside.
    variant: Option<Variant>,
    /// The math style in which the node being lowered is set, which
    /// decides whether scripts on a large operator are limits.
    math_style: MathStyle,
}

impl Lowering<'_> {
    fn text(&self, text: TextRef) -> &str {
        Texts {
            input: self.input,
            scratch: self.scratch,
        }
        .get(text)
    }

    /// Appends a node without children, entering the characters of a
    /// token or text in the ledger.
    fn leaf(&mut self, kind: Kind) -> NodeId {
        let texts = Texts {
            input: self.input,
            scratch: self.scratch,
        };
        if let Kind::Token(Token { text, .. }) | Kind::Text { text, .. } = kind {
            self.ledger.enter(text, texts);
        }
        self.tree.text_leaf(kind, texts)
    }

    /// The formula: a labelled table of one line when it carries a tag.
    fn root(&mut self, mut root: SynId) {
        // The body of an environment such as `equation` is the one list
        // of the formula, and its tag the formula's.
        while self.syntax.kind(root) == Syn::List {
            let mut children = self.syntax.children(root);
            match (children.next(), children.next()) {
                (Some(only), None) if self.syntax.kind(only) == Syn::List => root = only,
                _ => break,
            }
        }
        let tags = self.tags(root);
        if tags != NONE && self.labels && self.syntax.kind(root) == Syn::List {
            let layout = self.tree.add_layout(
                [Column {
                    align: Align::Center,
                    line_after: Line::None,
                }],
                [],
            );
            let table = self.tree.open(Kind::Table {
                role: TableRole::Equations,
                layout,
                labelled: true,
            });
            self.label(tags);
            self.node(root, Slot::Row);
            self.tree.close(table);
            self.drop_blank_labels(table);
            return;
        }
        self.node(root, Slot::Row);
    }

    /// The first tag among the items of a list, or none.
    fn tags(&self, list: SynId) -> SynId {
        if self.syntax.kind(list) != Syn::List {
            return NONE;
        }
        self.syntax
            .children(list)
            .find(|&child| matches!(self.syntax.kind(child), Syn::Tag { .. }))
            .unwrap_or(NONE)
    }

    /// Lowers node `id` into `slot`.
    #[allow(clippy::too_many_lines, reason = "one arm per kind of node")]
    fn node(&mut self, id: SynId, slot: Slot) {
        match self.syntax.kind(id) {
            // A group under a font switch is one identifier as the
            // argument of a font command is: `{\rm GL}` as `\mathrm{GL}`.
            Syn::List => match self.variant {
                Some(variant) if self.joins(id, variant) => self.joined(id, variant),
                _ => self.list(id, slot),
            },
            Syn::Letter { text } if self.text(text).chars().any(tables::is_left_out) => {
                self.symbol(text, slot);
            }
            Syn::Letter { text } => {
                // A precomposed letter is its base letter with combining
                // accents, as MathML reads it. Letters of ASCII are one
                // byte and have none.
                let text = if text.end() - text.start() > 1
                    && self
                        .text(text)
                        .chars()
                        .next()
                        .and_then(tables::decompose)
                        .is_some()
                {
                    let letter = self.text(text).to_owned();
                    crate::read::decomposed_letter(&letter, self.scratch).unwrap_or(text)
                } else {
                    text
                };
                self.marked(text, slot, Self::letter);
            }
            Syn::Number { text } => {
                let variant = self.variant.unwrap_or(Variant::Normal);
                self.leaf(Kind::Token(Token {
                    class: Class::Number,
                    text,
                    variant,
                }));
            }
            Syn::Symbol { text, .. } => self.marked(text, slot, Self::symbol),
            Syn::Spaced {
                text,
                before,
                after,
            } => {
                let entry = tables::dictionary_operator(self.text(text), Form::Infix);
                let operator = Operator {
                    form: Form::Infix,
                    properties: entry
                        .properties
                        .without(OperatorProperties::DICTIONARY_SPACING),
                    space_before: before,
                    space_after: after,
                    stated: Stated::FORM,
                    size: 0,
                };
                self.leaf(Kind::Token(Token {
                    class: Class::Operator(operator),
                    text,
                    variant: Variant::Normal,
                }));
            }
            Syn::Stretchy { text } => {
                let mut operator = tables::dictionary_operator(self.text(text), Form::Infix);
                operator.properties.set(OperatorProperties::STRETCHY, true);
                self.leaf(Kind::Token(Token {
                    class: Class::Operator(operator),
                    text,
                    variant: Variant::Normal,
                }));
            }
            Syn::Sized { text, size, side } => {
                // A delimiter of a fixed size keeps the class its command
                // gives it: opening, closing, relation, or ordinary.
                let (form, space) = match side {
                    Side::Open => (Form::Prefix, None),
                    Side::Close => (Form::Postfix, None),
                    Side::Middle => (Form::Infix, Some(5)),
                    Side::Plain => (Form::Infix, Some(0)),
                };
                let mut operator = tables::dictionary_operator(self.text(text), form);
                operator.properties.set(OperatorProperties::STRETCHY, false);
                operator.stated.set(Stated::FORM, true);
                operator.size = size;
                if let Some(space) = space {
                    operator.space_before = space;
                    operator.space_after = space;
                    operator
                        .properties
                        .set(OperatorProperties::DICTIONARY_SPACING, false);
                }
                self.leaf(Kind::Token(Token {
                    class: Class::Operator(operator),
                    text,
                    variant: Variant::Normal,
                }));
            }
            Syn::Operator { text } => {
                let characters = self.text(text);
                let mut operator = tables::dictionary_operator(characters, Form::Infix);
                operator.properties.set(OperatorProperties::STRETCHY, false);
                // An operator outside the dictionary has the spaces of the
                // atom class that TeX gives the command written for it.
                let mut chars = characters.chars();
                if let (Some(character), None) = (chars.next(), chars.next())
                    && !tables::is_operator_symbol(characters)
                    && let Some(name) = tables::latex::symbol(character)
                    && let Some((before, after)) =
                        tables::latex::command_class(character, name.get(1..).unwrap_or_default())
                            .spaces()
                {
                    operator.space_before = before;
                    operator.space_after = after;
                }
                self.leaf(Kind::Token(Token {
                    class: Class::Operator(operator),
                    text,
                    variant: Variant::Normal,
                }));
            }
            Syn::Function { text } => {
                self.leaf(Kind::Token(Token {
                    class: Class::FunctionName,
                    text,
                    variant: Variant::Normal,
                }));
            }
            Syn::Script { limits } => {
                let base = self.syntax.child(id, 0);
                let below = self.syntax.child(id, 1);
                let above = self.syntax.child(id, 2);
                if self.syntax.is_empty_list(below) && self.syntax.is_empty_list(above) {
                    self.node(base, slot);
                    return;
                }
                let stacked = self.is_stacked(id, limits);
                let kind = if stacked {
                    Kind::UnderOver(UnderOver {
                        accent_below: false,
                        accent_above: false,
                    })
                } else {
                    Kind::Script {
                        right_pairs: 1,
                        left_pairs: 0,
                    }
                };
                let node = self.tree.open(kind);
                self.node(base, Slot::Fixed);
                if stacked && limits == Limits::Stacked && self.math_style != MathStyle::Display {
                    // Limits that `\limits` sets outside display style do
                    // not move beside the operator.
                    self.fix_limits(node.saturating_add(1));
                }
                let outer = self.math_style;
                self.math_style = outer.script();
                for part in [below, above] {
                    self.node(part, Slot::Fixed);
                }
                self.math_style = outer;
                self.tree.close(node);
            }
            Syn::Fraction { line } => {
                let outer = self.math_style;
                self.math_style = outer.fraction();
                self.fixed_children(id, Kind::Fraction { line }, 2);
                self.math_style = outer;
            }
            Syn::Root => {
                let node = self.tree.open(Kind::Root);
                self.node(self.syntax.child(id, 0), Slot::Fixed);
                let outer = self.math_style;
                self.math_style = MathStyle::ScriptScript;
                self.node(self.syntax.child(id, 1), Slot::Fixed);
                self.math_style = outer;
                self.tree.close(node);
            }
            Syn::UnderOver {
                accent_below,
                accent_above,
                stretchy,
            } => {
                let node = self.tree.open(Kind::UnderOver(UnderOver {
                    accent_below,
                    accent_above,
                }));
                let base = self.syntax.child(id, 0);
                self.node(base, Slot::Fixed);
                let outer = self.math_style;
                self.math_style = outer.script();
                for (index, accent) in [(1, accent_below), (2, accent_above)] {
                    let item = self.syntax.child(id, index);
                    match self.syntax.kind(item) {
                        Syn::Symbol { text, .. } if accent => self.mark(text, stretchy),
                        _ => self.node(item, Slot::Fixed),
                    }
                }
                self.math_style = outer;
                self.tree.close(node);
            }
            Syn::Fence => self.fence(id),
            Syn::Text { variant } => self.text_node(id, variant, slot),
            Syn::TextRun { text } => self.text_run(text, Variant::Normal),
            Syn::Space { width } => {
                self.leaf(Kind::Space { width });
            }
            Syn::Style { math_style, colour } => {
                let node = self.tree.open(Kind::Style(Style { math_style, colour }));
                let content = self.syntax.first(id);
                let outer = self.math_style;
                self.math_style = math_style.unwrap_or(outer);
                self.node(content, Slot::Fixed);
                self.math_style = outer;
                self.tree.close(node);
            }
            Syn::Font { variant } => {
                let outer = self.variant.replace(variant);
                let content = self.syntax.first(id);
                self.font_content(content, slot, variant);
                self.variant = outer;
            }
            Syn::Choice => {
                // The branch for the math style in which it is set.
                let chosen = match self.math_style {
                    MathStyle::Display => 0,
                    MathStyle::Text => 1,
                    MathStyle::Script => 2,
                    MathStyle::ScriptScript => 3,
                };
                for (index, branch) in self.syntax.children(id).enumerate() {
                    if index == chosen {
                        self.node(branch, slot);
                    } else {
                        self.drop(branch, "math-choice");
                    }
                }
            }
            Syn::Phantom {
                shown,
                width,
                height,
                depth,
            } => {
                let node = self.tree.open(Kind::Phantom {
                    shown,
                    kept: Dimensions {
                        width,
                        height,
                        depth,
                    },
                });
                self.node(self.syntax.first(id), Slot::Fixed);
                self.tree.close(node);
            }
            Syn::Enclosure { notations } => {
                let node = self.tree.open(Kind::Enclosure {
                    notations: Notations::from_bits(notations),
                    names: TextRef::EMPTY,
                });
                self.node(self.syntax.first(id), Slot::Fixed);
                self.tree.close(node);
            }
            Syn::Table { kind, columns } => self.table(id, kind, columns),
            Syn::TableRow { .. } | Syn::Tag { .. } => {
                if slot != Slot::Item {
                    self.tree.leaf(Kind::Row);
                }
            }
            Syn::Verbatim {
                head,
                environment,
                square_brackets,
            } => {
                let node = self.tree.open(Kind::Verbatim(Verbatim {
                    notation: Notation::Latex,
                    form: if environment {
                        VerbatimForm::Environment
                    } else {
                        VerbatimForm::Command
                    },
                    head,
                    square_brackets,
                }));
                for child in self.syntax.children(id) {
                    self.node(child, Slot::Row);
                }
                self.tree.close(node);
            }
        }
    }

    /// Whether the scripts of the script node `id` are set below and
    /// above its base: scripts that `\limits` sets so, and the scripts of
    /// an operator with movable limits in display style.
    fn is_stacked(&self, id: SynId, limits: Limits) -> bool {
        match limits {
            Limits::Stacked => true,
            Limits::Beside => false,
            Limits::Default => {
                self.math_style == MathStyle::Display
                    && self.takes_movable_limits(self.syntax.child(id, 0))
            }
        }
    }

    /// Clears the movable limits of the operator at `id`.
    fn fix_limits(&mut self, id: NodeId) {
        if let Kind::Token(token) = self.tree.kind(id)
            && let Class::Operator(mut operator) = token.class
            && operator
                .properties
                .contains(OperatorProperties::MOVABLE_LIMITS)
        {
            operator
                .properties
                .set(OperatorProperties::MOVABLE_LIMITS, false);
            let texts = Texts {
                input: self.input,
                scratch: self.scratch,
            };
            self.tree.replace(
                id,
                Kind::Token(Token {
                    class: Class::Operator(operator),
                    ..token
                }),
                texts,
            );
        }
    }

    /// Whether a base takes its scripts as limits in display style: a
    /// large operator with movable limits, as a sum is, or a function name
    /// that takes limits, as `lim` is.
    fn takes_movable_limits(&self, base: SynId) -> bool {
        let base = self.sole(base);
        match self.syntax.kind(base) {
            Syn::Function { text } => tables::takes_limits(self.text(text)),
            Syn::Symbol { text } => {
                tables::operator(self.text(text), Form::Prefix).is_some_and(|entry| {
                    entry
                        .properties
                        .contains(OperatorProperties::MOVABLE_LIMITS)
                })
            }
            _ => false,
        }
    }

    /// Lowers the first `count` children of `id` in fixed places of a
    /// node of `kind`.
    fn fixed_children(&mut self, id: SynId, kind: Kind, count: usize) {
        let node = self.tree.open(kind);
        for index in 0..count {
            let child = self.syntax.child(id, index);
            self.node(child, Slot::Fixed);
        }
        self.tree.close(node);
    }

    /// Lowers a list: its items join the row around it in an item slot;
    /// elsewhere it is a row, or its one item in a fixed slot.
    fn list(&mut self, id: SynId, slot: Slot) {
        if slot == Slot::Item {
            self.items(id);
            return;
        }
        let row = self.tree.open(Kind::Row);
        self.items(id);
        self.tree.close(row);
        let texts = Texts {
            input: self.input,
            scratch: self.scratch,
        };
        self.tree.settle_forms(row, texts);
        if slot == Slot::Fixed && self.tree.has_one_child(row) && self.tree.next_id() > row {
            let only = row.saturating_add(1);
            if !self.tree.is_row(only) || slot == Slot::Fixed {
                self.tree.unwrap(row);
            }
        }
    }

    /// Lowers the items of a list as items of the node being built.
    fn items(&mut self, id: SynId) {
        let mut child = self.syntax.first(id);
        while child != NONE {
            if matches!(self.syntax.kind(child), Syn::Tag { .. }) {
                child = self.syntax.next(child);
                continue;
            }
            if self.is_prescript(child) {
                // Scripts on empty groups before an item are scripts on
                // its left, as `{}^{14}_6C` writes them.
                let mut count = 1;
                let mut base = self.syntax.next(child);
                while base != NONE && self.is_prescript(base) {
                    count += 1;
                    base = self.syntax.next(base);
                }
                if base != NONE && self.takes_prescripts(base) {
                    self.prescripted(child, count, base);
                    child = self.syntax.next(base);
                    continue;
                }
            }
            self.node(child, Slot::Item);
            child = self.syntax.next(child);
        }
    }

    /// Whether node `id` is a subscript or superscript on an empty group
    /// that is not a mark: primes or a degree sign that the author sets
    /// after the item before it.
    fn is_prescript(&self, id: SynId) -> bool {
        let Syn::Script {
            limits: Limits::Default,
        } = self.syntax.kind(id)
        else {
            return false;
        };
        if !self.syntax.is_empty_list(self.syntax.first(id)) {
            return false;
        }
        let below = self.syntax.child(id, 1);
        let above = self.syntax.child(id, 2);
        !(self.syntax.is_empty_list(below)
            && (self.syntax.is_empty_list(above) || self.is_mark(above)))
    }

    /// Whether node `id` is primes or a degree sign, alone or in a list.
    fn is_mark(&self, id: SynId) -> bool {
        let id = match self.syntax.kind(id) {
            Syn::List if self.syntax.next(self.syntax.first(id)) == NONE => self.syntax.first(id),
            _ => id,
        };
        match self.syntax.kind(id) {
            Syn::Symbol { text } => {
                let text = self.text(text);
                is_prime(text) || matches!(text, "\u{b0}" | "\u{2218}")
            }
            _ => false,
        }
    }

    /// Whether node `id` is an item that takes scripts on its left: not
    /// an operator symbol, a space or limits.
    fn takes_prescripts(&self, id: SynId) -> bool {
        match self.syntax.kind(id) {
            Syn::Letter { .. }
            | Syn::Number { .. }
            | Syn::Function { .. }
            | Syn::Font { .. }
            | Syn::Text { .. }
            | Syn::Fence
            | Syn::Fraction { .. }
            | Syn::Root
            | Syn::Enclosure { .. } => true,
            Syn::List => self.syntax.first(id) != NONE,
            Syn::Symbol { text } => !tables::is_operator_symbol(self.text(text)),
            Syn::Script { limits } => {
                !self.syntax.is_empty_list(self.syntax.child(id, 0)) && !self.is_stacked(id, limits)
            }
            _ => false,
        }
    }

    /// Lowers the `count` scripts on empty groups from `first` on as the
    /// scripts on the left of `base`, with the scripts of `base` on its
    /// right.
    fn prescripted(&mut self, first: SynId, count: u32, base: SynId) {
        let node = self.tree.open(Kind::Script {
            right_pairs: 1,
            left_pairs: count,
        });
        let scripted = matches!(self.syntax.kind(base), Syn::Script { .. });
        let item = if scripted {
            self.syntax.child(base, 0)
        } else {
            base
        };
        self.node(item, Slot::Fixed);
        let outer = self.math_style;
        self.math_style = outer.script();
        if scripted {
            self.node(self.syntax.child(base, 1), Slot::Fixed);
            self.node(self.syntax.child(base, 2), Slot::Fixed);
        } else {
            self.tree.leaf(Kind::Row);
            self.tree.leaf(Kind::Row);
        }
        let mut prescript = first;
        for _ in 0..count {
            self.node(self.syntax.child(prescript, 1), Slot::Fixed);
            self.node(self.syntax.child(prescript, 2), Slot::Fixed);
            prescript = self.syntax.next(prescript);
        }
        self.math_style = outer;
        self.tree.close(node);
    }

    /// Lowers the content of a font command: letters side by side in an
    /// upright or other style that is not italic are one identifier, as
    /// `\mathrm{dx}` names one thing.
    fn font_content(&mut self, content: SynId, slot: Slot, variant: Variant) {
        if self.joins(content, variant) {
            self.joined(content, variant);
        } else {
            self.node(content, slot);
        }
    }

    /// Whether the list `content` in `variant` is one identifier: letters
    /// with the digits, ordinary symbols and accented letters among
    /// them, as `\mathrm{k_10}` writes one, in a style that is not
    /// italic.
    fn joins(&self, content: SynId, variant: Variant) -> bool {
        if variant == Variant::Italic || self.syntax.kind(content) != Syn::List {
            return false;
        }
        let mut letters = 0;
        self.syntax.children(content).count() > 1
            && self.syntax.children(content).all(|child| {
                letters += usize::from(matches!(self.syntax.kind(child), Syn::Letter { .. }));
                self.identifier_part(child).is_some()
            })
            && letters > 0
    }

    /// Lowers the list `content`, which [`Self::joins`], as one identifier.
    fn joined(&mut self, content: SynId, variant: Variant) {
        let start = self.scratch.len();
        for child in self.syntax.children(content) {
            match self.identifier_part(child) {
                Some(Part::Text(text)) => append_text(self.scratch, self.input, text),
                Some(Part::Char(character)) => self.scratch.push(character),
                None => {}
            }
        }
        self.leaf(Kind::Token(Token {
            class: Class::Identifier,
            text: TextRef::scratch(start, self.scratch.len()),
            variant,
        }));
    }

    /// The only child of a list, or the node itself.
    fn sole(&self, id: SynId) -> SynId {
        let first = self.syntax.first(id);
        if self.syntax.kind(id) == Syn::List && first != NONE && self.syntax.next(first) == NONE {
            first
        } else {
            id
        }
    }

    /// What a child of a styled run adds to an identifier: a letter, a
    /// digit, an ordinary symbol, or a letter with an accent that
    /// composes with it; none for anything else.
    fn identifier_part(&self, child: SynId) -> Option<Part> {
        match self.syntax.kind(child) {
            Syn::Letter { text } | Syn::Number { text } => Some(Part::Text(text)),
            Syn::Symbol { text } => {
                let characters = self.text(text);
                let ordinary = characters == "_"
                    || [Form::Infix, Form::Prefix, Form::Postfix]
                        .iter()
                        .all(|&form| tables::operator(characters, form).is_none());
                // A control character is left out on its own.
                (ordinary && !characters.is_empty() && !characters.chars().any(tables::is_left_out))
                    .then_some(Part::Text(text))
            }
            Syn::UnderOver {
                accent_below: false,
                accent_above: true,
                ..
            } => {
                let base = self.sole(self.syntax.child(child, 0));
                let below = self.syntax.child(child, 1);
                let accent = self.syntax.child(child, 2);
                let (Syn::Letter { text: base }, Syn::Symbol { text: mark, .. }) =
                    (self.syntax.kind(base), self.syntax.kind(accent))
                else {
                    return None;
                };
                if !self.syntax.is_empty_list(below) {
                    return None;
                }
                let mut base = self.text(base).chars();
                let mut mark = self.text(mark).chars();
                let (Some(letter), None, Some(mark), None) =
                    (base.next(), base.next(), mark.next(), mark.next())
                else {
                    return None;
                };
                let combining = super::parse::combining_accent(mark).unwrap_or(mark);
                tables::compose(letter, combining).map(Part::Char)
            }
            _ => None,
        }
    }

    /// Lowers a symbol: a letter-like character is an identifier, a
    /// character of the operator dictionary an operator, anything else an
    /// identifier. A bracket written plainly does not stretch.
    fn symbol(&mut self, text: TextRef, slot: Slot) {
        let characters = self.text(text);
        // Invisible operators among other characters are noise, as
        // MathML input reads them.
        let noise = characters.chars().nth(1).is_some()
            && !tables::is_invisible_operator(characters)
            && characters
                .chars()
                .any(|c| matches!(c, '\u{2061}'..='\u{2064}'));
        if noise || characters.chars().any(tables::is_left_out) {
            // Control characters and invisible format characters never
            // reach the output.
            let kept = self.without_left_out(
                text,
                if noise {
                    is_left_out_of_text
                } else {
                    tables::is_left_out
                },
            );
            if kept.start() == kept.end() {
                // A place that needs a node keeps an empty row.
                if slot != Slot::Item {
                    self.tree.leaf(Kind::Row);
                }
                return;
            }
            self.symbol(kept, slot);
            return;
        }
        if characters == "\u{b0}" {
            crate::read::degree_sign(self.tree, self.input, self.scratch, self.ledger);
            return;
        }
        let single = characters.chars().nth(1).is_none();
        if !tables::is_operator_symbol(characters) && !is_prime(characters) {
            let variant = match self.variant {
                Some(variant) => variant,
                None if single => Variant::Italic,
                None => Variant::Normal,
            };
            self.leaf(Kind::Token(Token {
                class: Class::Identifier,
                text,
                variant,
            }));
            return;
        }
        let mut operator = tables::dictionary_operator(characters, Form::Infix);
        operator.properties.set(OperatorProperties::STRETCHY, false);
        // TeX sets the bars as ordinary symbols; `\mid` is the relation.
        operator
            .stated
            .set(Stated::ORDINARY, matches!(characters, "|" | "\u{2016}"));
        self.leaf(Kind::Token(Token {
            class: Class::Operator(operator),
            text,
            variant: Variant::Normal,
        }));
    }

    /// Lowers the mark of an accent: an operator with the accent
    /// property, and with the stretch that the command states, as
    /// `\hat` and `\widehat` do.
    fn mark(&mut self, text: TextRef, stretchy: Option<bool>) {
        let mut operator = tables::dictionary_operator(self.text(text), Form::Postfix);
        operator.properties.set(OperatorProperties::ACCENT, true);
        if let Some(stretchy) = stretchy {
            operator
                .properties
                .set(OperatorProperties::STRETCHY, stretchy);
            operator.stated.set(Stated::STRETCH, true);
        }
        self.leaf(Kind::Token(Token {
            class: Class::Operator(operator),
            text,
            variant: Variant::Normal,
        }));
    }

    /// Lowers a fence of stretchy delimiters.
    fn fence(&mut self, id: SynId) {
        let node = self.tree.open(Kind::Fence { stretchy: true });
        let open = self.syntax.child(id, 0);
        let content = self.syntax.child(id, 1);
        let close = self.syntax.child(id, 2);
        self.delimiter(open, Form::Prefix);
        let row = self.tree.open(Kind::Row);
        self.items(content);
        self.tree.close(row);
        let texts = Texts {
            input: self.input,
            scratch: self.scratch,
        };
        self.tree.settle_forms(row, texts);
        self.delimiter(close, Form::Postfix);
        self.tree.close(node);
    }

    fn delimiter(&mut self, id: SynId, form: Form) {
        let text = match self.syntax.kind(id) {
            Syn::Symbol { text, .. } => text,
            _ => TextRef::EMPTY,
        };
        let operator = Operator {
            form,
            properties: OperatorProperties::STRETCHY.union(OperatorProperties::FENCE),
            space_before: 0,
            space_after: 0,
            stated: Stated::NONE,
            size: 0,
        };
        self.leaf(Kind::Token(Token {
            class: Class::Operator(operator),
            text,
            variant: Variant::Normal,
        }));
    }

    /// Lowers a letter: an identifier in the letter style in force.
    fn letter(&mut self, text: TextRef, _slot: Slot) {
        let mut characters = self.text(text).chars();
        // A styled letter of Unicode, such as U+1D465 for an italic x,
        // is its plain letter in its style, with any marks after it.
        if let Some(styled) = characters.next()
            && characters.clone().all(tables::is_combining)
            && let Some((plain, variant)) = tables::plain_letter(styled)
        {
            let start = self.scratch.len();
            self.scratch.push(plain);
            let rest = text.slice(styled.len_utf8(), text.end() - text.start());
            append_text(self.scratch, self.input, rest);
            self.leaf(Kind::Token(Token {
                class: Class::Identifier,
                text: TextRef::scratch(start, self.scratch.len()),
                variant,
            }));
            return;
        }
        let variant = self.variant.unwrap_or(Variant::Italic);
        self.leaf(Kind::Token(Token {
            class: Class::Identifier,
            text,
            variant,
        }));
    }

    /// Lowers the text of a letter or symbol that may end in combining
    /// accents, as `lower` lowers text without them. Each of the last
    /// [`tables::MAX_ACCENTS`] accents that follows other text becomes the
    /// item of an `UnderOver` node over what comes before it, the last
    /// accent outermost; accents before those stay in the text.
    fn marked(&mut self, text: TextRef, slot: Slot, lower: fn(&mut Self, TextRef, Slot)) {
        let mut accents = [(0, '\0'); tables::MAX_ACCENTS];
        let mut count = 0;
        let mut rest = self.text(text);
        while count < tables::MAX_ACCENTS
            && let Some(last) = rest.chars().next_back()
            && rest.chars().nth(1).is_some()
            && tables::is_combining_accent(last)
        {
            let split = rest.len() - last.len_utf8();
            if let Some(place) = accents.get_mut(count) {
                *place = (split, last);
            }
            count += 1;
            rest = rest.get(..split).unwrap_or("");
        }
        // Accents stand over a character that is not an accent.
        if count > 0 && rest.chars().all(tables::is_combining_accent) {
            count = 0;
            rest = self.text(text);
        }
        if count == 0 {
            lower(self, text, slot);
            return;
        }
        let base_len = rest.len();
        let accents = accents.get(..count).unwrap_or(&[]);
        let mut nodes = [0; tables::MAX_ACCENTS];
        for (node, &(_, accent)) in nodes.iter_mut().zip(accents) {
            let below = tables::is_accent_below(accent);
            *node = self.tree.open(Kind::UnderOver(UnderOver {
                accent_below: below,
                accent_above: !below,
            }));
        }
        lower(self, text.slice(0, base_len), Slot::Fixed);
        for (&node, &(split, accent)) in nodes.iter().zip(accents).rev() {
            let mark = text.slice(split, split + accent.len_utf8());
            if tables::is_accent_below(accent) {
                self.mark(mark, None);
                self.tree.leaf(Kind::Row);
            } else {
                self.tree.leaf(Kind::Row);
                self.mark(mark, None);
            }
            self.tree.close(node);
        }
    }

    /// Lowers text: its runs become text, and the formulas inside it are
    /// items beside them. A formula that is one symbol which text cannot
    /// write, such as `$\lambda$`, is a character of the text.
    fn text_node(&mut self, id: SynId, variant: Variant, slot: Slot) {
        let start = self.scratch.len();
        let mut pending: Option<TextRef> = None;
        let mut items = 0;
        let row = (slot != Slot::Item).then(|| self.tree.open(Kind::Row));
        let syntax = self.syntax;
        let mut current_start = start;
        for piece in syntax.children(id) {
            let character = self.text_character(piece);
            match (self.syntax.kind(piece), character) {
                (Syn::TextRun { text }, _) | (_, Some(text)) => {
                    pending = Some(match pending {
                        None => text,
                        Some(so_far)
                            if so_far.is_scratch() == text.is_scratch()
                                && so_far.end() == text.start() =>
                        {
                            so_far.extended_to(text.end())
                        }
                        Some(so_far) => {
                            current_start = self.scratch.len();
                            append_text(self.scratch, self.input, so_far);
                            append_text(self.scratch, self.input, text);
                            TextRef::scratch(current_start, self.scratch.len())
                        }
                    });
                }
                (Syn::Text { variant: inner }, _) => {
                    if let Some(text) = pending.take() {
                        self.text_run(text, variant);
                        items += 1;
                    }
                    self.text_node(piece, inner, Slot::Item);
                    items += 1;
                }
                _ => {
                    if let Some(text) = pending.take() {
                        self.text_run(text, variant);
                        items += 1;
                    }
                    let outer = self.variant.take();
                    self.node(piece, Slot::Item);
                    self.variant = outer;
                    items += 1;
                }
            }
        }
        if let Some(text) = pending.take() {
            self.text_run(text, variant);
            items += 1;
        }
        let _ = (items, current_start);
        if let Some(row) = row {
            self.tree.close(row);
            if slot == Slot::Fixed && self.tree.has_one_child(row) {
                self.tree.unwrap(row);
            }
        }
    }

    /// The character that a formula inside text stands for, when it is
    /// one symbol that text writes as math: a Greek letter or a symbol
    /// with a command.
    fn text_character(&self, piece: SynId) -> Option<TextRef> {
        if self.syntax.kind(piece) != Syn::List {
            return None;
        }
        let mut children = self.syntax.children(piece);
        let only = children.next()?;
        if children.next().is_some() {
            return None;
        }
        let Syn::Symbol { text, .. } = self.syntax.kind(only) else {
            return None;
        };
        let mut characters = self.text(text).chars();
        let character = characters.next()?;
        let symbol = characters.next().is_none()
            && !character.is_ascii_alphanumeric()
            && (tables::is_greek_letter(character)
                || tables::is_math_symbol(character)
                || matches!(character, '<' | '>' | '\\' | '~' | '^'));
        symbol.then_some(text)
    }

    /// Lowers a run of text; whitespace alone is a space.
    fn text_run(&mut self, text: TextRef, variant: Variant) {
        let characters = self.text(text);
        if characters.is_empty() {
            return;
        }
        if characters.chars().all(char::is_whitespace) {
            self.leaf(Kind::Space { width: 6 });
            return;
        }
        // Control characters never reach the output, and invisible
        // operators are noise in text, as MathML input reads them.
        let text = if characters.chars().any(is_left_out_of_text) {
            self.without_left_out(text, is_left_out_of_text)
        } else {
            text
        };
        self.leaf(Kind::Text { text, variant });
    }

    /// Lowers the label of a row from its tag: the tag's text in
    /// parentheses, or as it stands for `\tag*`.
    fn label(&mut self, tag: SynId) {
        let row = self.tree.open(Kind::Row);
        if tag != NONE {
            let starred = matches!(self.syntax.kind(tag), Syn::Tag { starred: true });
            let content = self.syntax.first(tag);
            if !starred {
                let open = self.scratch_text("(");
                self.leaf(Kind::Text {
                    text: open,
                    variant: Variant::Normal,
                });
            }
            self.node(content, Slot::Item);
            if !starred {
                let close = self.scratch_text(")");
                self.leaf(Kind::Text {
                    text: close,
                    variant: Variant::Normal,
                });
            }
        }
        self.tree.close(row);
    }

    fn scratch_text(&mut self, text: &str) -> TextRef {
        let start = self.scratch.len();
        self.scratch.push_str(text);
        TextRef::scratch(start, self.scratch.len())
    }

    /// Records the characters of `id`, which lowering leaves out in the
    /// step `step`.
    fn drop(&mut self, id: SynId, step: &'static str) {
        let syntax = self.syntax;
        match syntax.kind(id) {
            Syn::TextRun { text }
            | Syn::Letter { text }
            | Syn::Number { text }
            | Syn::Symbol { text, .. } => {
                let texts = Texts {
                    input: self.input,
                    scratch: self.scratch,
                };
                for character in texts.get(text).chars() {
                    self.ledger.left_out(step, character);
                }
            }
            _ => {
                for child in syntax.children(id) {
                    self.drop(child, step);
                }
            }
        }
    }

    /// Copies the characters of `text` that reach the output to the
    /// scratch buffer and records the others as left out: the
    /// characters that `left_out` selects, which include the control
    /// characters and invisible format characters.
    fn without_left_out(&mut self, text: TextRef, left_out: fn(char) -> bool) -> TextRef {
        let start = self.scratch.len();
        let mut offset = 0;
        while let Some(character) = self
            .text(text)
            .get(offset..)
            .and_then(|rest| rest.chars().next())
        {
            offset += character.len_utf8();
            if tables::is_left_out(character) {
                self.ledger.left_out("dropped-characters", character);
            } else if left_out(character) {
                self.ledger.left_out("invisible-operators", character);
            } else {
                self.scratch.push(character);
            }
        }
        TextRef::scratch(start, self.scratch.len())
    }

    /// Lowers a table.
    fn table(&mut self, id: SynId, kind: TableKind, spec: TextRef) {
        let syntax = self.syntax;
        // A row break after the last row starts no row.
        let mut count = syntax.children(id).count();
        if count > 1
            && syntax
                .children(id)
                .last()
                .is_some_and(|last| self.is_blank_row(last))
        {
            count -= 1;
        }
        let rows = || syntax.children(id).take(count);
        let width = rows()
            .map(|row| syntax.children(row).count())
            .max()
            .unwrap_or(0);
        // `eqnarray` makes two cells of each row.
        let width = if kind == TableKind::Eqnarray && width > 0 {
            2
        } else {
            width
        };
        if width == 0 {
            self.tree.leaf(Kind::Row);
            return;
        }
        let tagged = rows().any(|row| self.row_tag(row) != NONE);
        if tagged && !self.labels {
            for row in rows() {
                let tag = self.row_tag(row);
                if tag != NONE {
                    self.drop(tag, "table-labels");
                }
            }
        }
        let labelled = tagged && self.labels;
        let texts = Texts {
            input: self.input,
            scratch: self.scratch,
        };
        let columns = Columns {
            kind,
            spec: texts.get(spec).chars().peekable(),
            index: 0,
            width,
        };
        let row_lines = rows()
            .take(count.saturating_sub(1))
            .map(|row| match syntax.kind(row) {
                Syn::TableRow { line_after: 1, .. } => Line::Solid,
                Syn::TableRow { line_after: 2, .. } => Line::Dashed,
                _ => Line::None,
            });
        let layout = self.tree.add_layout(columns, row_lines);
        let role = match kind {
            TableKind::Aligned | TableKind::Eqnarray | TableKind::Gathered => TableRole::Equations,
            TableKind::Matrix | TableKind::Array | TableKind::Cases => TableRole::Matrix,
        };
        let table = self.tree.open(Kind::Table {
            role,
            layout,
            labelled,
        });
        // The cells of a matrix are in text style.
        let outer = self.math_style;
        if role == TableRole::Matrix {
            self.math_style = outer.max(MathStyle::Text);
        }
        for row in rows() {
            if labelled {
                let tag = self.row_tag(row);
                self.label(tag);
            }
            if kind == TableKind::Eqnarray {
                self.eqnarray_cells(row);
                continue;
            }
            let mut cells = syntax.children(row);
            for _ in 0..width {
                let cell = self.tree.open(Kind::Row);
                if let Some(content) = cells.next() {
                    self.items(content);
                }
                self.tree.close(cell);
                let texts = Texts {
                    input: self.input,
                    scratch: self.scratch,
                };
                self.tree.settle_forms(cell, texts);
            }
        }
        self.math_style = outer;
        self.tree.close(table);
        self.drop_blank_labels(table);
    }

    /// Leaves out the labels of the table `id`, just closed, when none
    /// writes anything.
    fn drop_blank_labels(&mut self, id: NodeId) {
        let texts = Texts {
            input: self.input,
            scratch: self.scratch,
        };
        self.tree.drop_blank_labels(id, texts);
    }

    /// The tag of a row: the first that one of its cells holds.
    fn row_tag(&self, row: SynId) -> SynId {
        self.syntax
            .children(row)
            .map(|cell| self.tags(cell))
            .find(|&tag| tag != NONE)
            .unwrap_or(NONE)
    }

    /// The cells of a row of `eqnarray`: the left-hand side, and the
    /// relation with the right-hand side in one cell.
    fn eqnarray_cells(&mut self, row: SynId) {
        let syntax = self.syntax;
        let mut cells = syntax.children(row);
        let first = self.tree.open(Kind::Row);
        if let Some(content) = cells.next() {
            self.items(content);
        }
        self.tree.close(first);
        let second = self.tree.open(Kind::Row);
        for content in cells {
            self.items(content);
        }
        self.tree.close(second);
        let texts = Texts {
            input: self.input,
            scratch: self.scratch,
        };
        self.tree.settle_forms(first, texts);
        let texts = Texts {
            input: self.input,
            scratch: self.scratch,
        };
        self.tree.settle_forms(second, texts);
    }

    /// Whether a row holds one empty cell.
    fn is_blank_row(&self, row: SynId) -> bool {
        let mut cells = self.syntax.children(row);
        cells
            .next()
            .is_some_and(|cell| self.syntax.is_empty_list(cell))
            && cells.next().is_none()
    }
}

/// A part of an identifier that a styled run joins.
enum Part {
    Text(TextRef),
    Char(char),
}

/// The columns of a table of `width` columns, by the kind of table. The
/// columns of an `array` come from its column specification: `l`, `c` and
/// `r`, with `|` for a solid line and `:` for a dashed line after a
/// column; paragraph columns are aligned left, and `@{…}` and `!{…}` are
/// skipped. Columns that the specification does not give are centred.
struct Columns<'s> {
    kind: TableKind,
    spec: std::iter::Peekable<std::str::Chars<'s>>,
    index: usize,
    width: usize,
}

impl Columns<'_> {
    /// The alignment of the next column of the specification and the
    /// line after it.
    fn next_in_spec(&mut self) -> Option<(Align, Line)> {
        let mut depth = 0_u32;
        let align = loop {
            let character = self.spec.next()?;
            match character {
                '{' => depth += 1,
                '}' => depth = depth.saturating_sub(1),
                _ if depth > 0 => {}
                'l' | 'p' | 'm' | 'b' => break Align::Left,
                'c' => break Align::Center,
                'r' => break Align::Right,
                _ => {}
            }
        };
        // Paragraph columns take a width in braces.
        if self.spec.peek() == Some(&'{') {
            let mut depth = 0_u32;
            for character in self.spec.by_ref() {
                match character {
                    '{' => depth += 1,
                    '}' => depth = depth.saturating_sub(1),
                    _ => {}
                }
                if depth == 0 {
                    break;
                }
            }
        }
        let mut line = Line::None;
        while let Some(&character) = self.spec.peek() {
            match character {
                '|' => line = Line::Solid,
                ':' => line = Line::Dashed,
                ' ' => {}
                _ => break,
            }
            self.spec.next();
        }
        Some((align, line))
    }
}

impl Iterator for Columns<'_> {
    type Item = Column;

    fn next(&mut self) -> Option<Column> {
        if self.index >= self.width {
            return None;
        }
        let index = self.index;
        self.index += 1;
        let (align, line_after) = match self.kind {
            TableKind::Matrix | TableKind::Gathered => (Align::Center, Line::None),
            TableKind::Aligned | TableKind::Eqnarray if index.is_multiple_of(2) => {
                (Align::Right, Line::None)
            }
            TableKind::Cases | TableKind::Aligned | TableKind::Eqnarray => {
                (Align::Left, Line::None)
            }
            TableKind::Array => self.next_in_spec().unwrap_or((Align::Center, Line::None)),
        };
        // No line follows the last column.
        let line_after = if self.index == self.width {
            Line::None
        } else {
            line_after
        };
        Some(Column { align, line_after })
    }
}

/// Whether text is primes only.
fn is_prime(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| matches!(c, '\'' | '\u{2032}'..='\u{2034}' | '\u{2057}'))
}

/// Whether a character of text is left out: a control character or an
/// invisible operator.
fn is_left_out_of_text(character: char) -> bool {
    tables::is_left_out(character) || matches!(character, '\u{2061}'..='\u{2064}')
}
