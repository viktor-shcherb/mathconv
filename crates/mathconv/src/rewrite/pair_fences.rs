//! Pairs the bracket operators of a row into `Fence` nodes and settles
//! the form of every vertical bar that stays without a partner.
//!
//! A row is scanned once, when the walker reaches it, with a stack of
//! open delimiters threaded through the marks of their nodes, so the
//! work is linear in the length of the row.

use super::{Action, Context, Reach, Rule, Scope};
use crate::tables;
use crate::tree::{
    Align, Class, Features, Form, Kind, Kinds, NodeId, Operator, OperatorProperties, Slot, Stated,
    TableRole, Texts, Token, Tree,
};

pub const RULE: Rule = Rule {
    name: "pair-fences",
    scope: Scope::All,
    reach: Reach::Row,
    needs: Features::DELIMITER,
    kinds: Kinds::TOKEN,
    changes,
    visit,
};

/// What the scan of a row decided about a node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mark {
    #[default]
    None,
    /// An open delimiter that waits for its partner; holds the open
    /// delimiter below it on the stack, or 0.
    Stacked(NodeId),
    /// An opening delimiter whose partner is this sibling.
    Opens(NodeId),
    /// A closing delimiter that has its partner.
    Closes,
    /// A bar that has no partner and stands inside this open delimiter,
    /// or inside none when the id is 0.
    Within(NodeId),
    /// The content row of a fence of braces.
    Braces,
    /// A table that is the whole content of a fence.
    Fenced,
    /// The table of the body of an environment kept as written.
    Body,
    /// A bar without a partner, with the form it has among its siblings.
    Lone(Form),
    /// An opening delimiter without a partner that stands directly before
    /// a table; holds the node after the table, where the fence it
    /// opens ends.
    Embraces(NodeId),
    /// A table directly before a closing delimiter without a partner;
    /// holds that delimiter.
    Surrounded(NodeId),
    /// The letter that is the base of a script and ends the name of a
    /// function; holds the first letter of the name.
    NameFrom(NodeId),
}

/// The kind of bracket a delimiter is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Family {
    Round,
    Square,
    Brace,
    Angle,
    Ceiling,
    Floor,
    Bar,
    DoubleBar,
}

/// Whether a delimiter opens, closes, or does either by position.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Open,
    Close,
    Either,
}

/// The divides sign and the parallel sign, which several producers use
/// as the vertical bar and the double bar. Between two items each stays a
/// relation, `\mid` and `\parallel`; where a delimiter stands it is the
/// bar.
fn plain_bar(text: &str) -> &str {
    match text {
        "\u{2223}" => "|",
        "\u{2225}" => "\u{2016}",
        _ => text,
    }
}

fn classify(text: &str) -> Option<(Family, Role)> {
    Some(match text {
        "(" => (Family::Round, Role::Open),
        ")" => (Family::Round, Role::Close),
        "[" => (Family::Square, Role::Open),
        "]" => (Family::Square, Role::Close),
        "{" => (Family::Brace, Role::Open),
        "}" => (Family::Brace, Role::Close),
        // The older angle brackets are written as the mathematical ones.
        "\u{27e8}" | "\u{2329}" | "\u{3008}" => (Family::Angle, Role::Open),
        "\u{27e9}" | "\u{232a}" | "\u{3009}" => (Family::Angle, Role::Close),
        "\u{2308}" => (Family::Ceiling, Role::Open),
        "\u{2309}" => (Family::Ceiling, Role::Close),
        "\u{230a}" => (Family::Floor, Role::Open),
        "\u{230b}" => (Family::Floor, Role::Close),
        "|" | "\u{2223}" => (Family::Bar, Role::Either),
        "\u{2016}" | "\u{2225}" => (Family::DoubleBar, Role::Either),
        _ => return None,
    })
}

/// Whether a delimiter of family `close` ends one of family `open`:
/// the same family, or round and square brackets in either combination,
/// which write a half-open interval.
fn closes(open: Family, close: Family) -> bool {
    open == close
        || (matches!(open, Family::Round | Family::Square)
            && matches!(close, Family::Round | Family::Square))
}

fn changes(_: &Tree, _: NodeId, kind: Kind, texts: Texts) -> bool {
    delimiter_of(kind, texts).is_some()
}

fn visit(tree: &Tree, id: NodeId, kind: Kind, context: &mut Context) -> Action {
    match kind {
        Kind::Row | Kind::Unknown => {
            scan(tree, id, context);
            Action::Keep
        }
        Kind::Fence { .. } => {
            if let Some(parts) = tree.fence_parts(id)
                && is_brace(tree, parts.open, parts.close, context.texts())
            {
                fit(context.marks, tree);
                set(context.marks, parts.content, Mark::Braces);
            }
            // A table with a delimiter on one side only, as `cases` has,
            // stays as it is.
            if let Some(parts) = tree.fence_parts(id)
                && delimiter(tree, parts.open, context.texts()).is_some()
                && delimiter(tree, parts.close, context.texts()).is_some()
                && let Some(table) = tree.whole_content(parts.content)
                && is_left_lines(tree, table)
            {
                fit(context.marks, tree);
                set(context.marks, table, Mark::Fenced);
            }
            Action::Keep
        }
        Kind::Table {
            role,
            layout,
            labelled,
        } => match mark(context.marks, id) {
            Mark::Fenced if role == TableRole::Equations => Action::Replace(Kind::Table {
                role: TableRole::Matrix,
                layout,
                labelled,
            }),
            Mark::Surrounded(close) => Action::EncloseClosing {
                node: Kind::Fence {
                    stretchy: stretchy(tree, delimiter_token(tree, close), false, context.texts()),
                },
                close,
            },
            _ => Action::Keep,
        },
        Kind::Token(token) => match mark(context.marks, id) {
            Mark::Embraces(until) => Action::EncloseOpening {
                node: Kind::Fence {
                    stretchy: stretchy(tree, id, true, context.texts()),
                },
                until,
            },
            Mark::Opens(close) => Action::Enclose {
                node: Kind::Fence {
                    stretchy: stretchy(tree, id, true, context.texts())
                        && stretchy(tree, delimiter_token(tree, close), false, context.texts()),
                },
                close,
            },
            Mark::Lone(form) => Action::Replace(Kind::Token(Token {
                class: Class::Operator(operator_in(context.texts().get(token.text), form, token)),
                ..token
            })),
            _ if lone_in_slot(tree, id, context) => Action::Replace(Kind::Token(Token {
                class: Class::Operator(operator_in(
                    context.texts().get(token.text),
                    Form::Prefix,
                    token,
                )),
                ..token
            })),
            _ => Action::Keep,
        },
        _ => Action::Keep,
    }
}

/// Whether the token at `id` is a bar that stands alone where one node
/// stands, as the script of a base does, and so has no items around it.
fn lone_in_slot(tree: &Tree, id: NodeId, context: &Context) -> bool {
    matches!(context.slot, Slot::Fixed | Slot::Row)
        && matches!(
            delimiter(tree, id, context.texts()),
            Some((_, Role::Either))
        )
        && current_form(tree, id) == Some(Form::Infix)
}

/// Whether `open` and `close` are the braces of a set.
fn is_brace(tree: &Tree, open: NodeId, close: NodeId, texts: Texts) -> bool {
    let family = |id| delimiter(tree, id, texts).map(|(family, _)| family);
    family(open) == Some(Family::Brace) && family(close) == Some(Family::Brace)
}

/// The family and role of the delimiter at `id`, when it is one. A
/// closing delimiter that is the base of a script, as in `|x|_F`, is one
/// as well; it can only close.
fn delimiter(tree: &Tree, id: NodeId, texts: Texts) -> Option<(Family, Role)> {
    delimiter_of(tree.kind(id), texts).or_else(|| scripted_closer(tree, id, texts))
}

/// The family and role of the closing delimiter that is the base of the
/// script at `id`.
fn scripted_closer(tree: &Tree, id: NodeId, texts: Texts) -> Option<(Family, Role)> {
    let Kind::Script {
        left_pairs: 0,
        right_pairs,
    } = tree.kind(id)
    else {
        return None;
    };
    let base = tree.children(id).next()?;
    match delimiter_of(tree.kind(base), texts)? {
        found @ (_, Role::Close | Role::Either) if right_pairs > 0 => Some(found),
        _ => None,
    }
}

/// Whether the node at `id` is a script on a delimiter.
fn is_scripted(tree: &Tree, id: NodeId) -> bool {
    matches!(tree.kind(id), Kind::Script { .. })
}

/// The delimiter token that ends at `id`: the node itself, or the base
/// of the script that it is.
fn delimiter_token(tree: &Tree, id: NodeId) -> NodeId {
    if is_scripted(tree, id) {
        tree.children(id).next().unwrap_or(id)
    } else {
        id
    }
}

/// The family and role of a node of kind `kind` as a delimiter, when it
/// is one.
fn delimiter_of(kind: Kind, texts: Texts) -> Option<(Family, Role)> {
    match kind {
        // An operator whose source fixed it as infix, as `\bigm|` does,
        // is no delimiter.
        Kind::Token(Token {
            class: Class::Operator(operator),
            ..
        }) if operator.stated.contains(Stated::FORM) && operator.form == Form::Infix => None,
        Kind::Token(Token {
            class: Class::Operator(_),
            text,
            ..
        }) => classify(texts.get(text)),
        _ => None,
    }
}

fn mark(marks: &[Mark], id: NodeId) -> Mark {
    usize::try_from(id)
        .ok()
        .and_then(|i| marks.get(i))
        .copied()
        .unwrap_or_default()
}

/// Makes room for a mark for each node of `tree`.
fn fit(marks: &mut Vec<Mark>, tree: &Tree) {
    let size = usize::try_from(tree.next_id()).unwrap_or(0);
    if marks.len() < size {
        marks.resize(size, Mark::None);
    }
}

fn set(marks: &mut [Mark], id: NodeId, value: Mark) {
    if let Some(slot) = usize::try_from(id).ok().and_then(|i| marks.get_mut(i)) {
        *slot = value;
    }
}

/// What the item before a bar is, which decides whether the bar opens.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Previous {
    /// The bar starts the row.
    Start,
    Operator,
    Operand,
}

/// Pairs the delimiters among the children of `row`, recording the
/// result in the marks, and settles the forms of lone bars.
///
/// A delimiter of a kind that only opens or only closes pairs with the
/// open delimiter on top of the stack when `closes` allows it; any other
/// closing delimiter stays as written. The bars of a kind that pair by
/// counting (see [`Counted`]) alternate between opening and closing.
/// Any other bar opens at the start of the row or after an operator,
/// closes the bar on top of the stack when it follows an operand, and
/// is otherwise lone. Open delimiters left on the stack at the end of
/// the row stay as written.
fn scan(tree: &Tree, row: NodeId, context: &mut Context) {
    let Context {
        input,
        scratch,
        marks,
        ..
    } = &mut *context;
    let texts = Texts {
        input,
        scratch: scratch.as_str(),
    };
    fit(marks, tree);
    let family = |id| delimiter(tree, id, texts).map(|(family, _)| family);
    let mut top: NodeId = 0;
    let mut previous = Previous::Start;
    let mut bars = false;
    let mut counted = Counted::default();
    let mut before: Option<NodeId> = None;
    for id in tree.children(row) {
        let preceding = before.replace(id);
        previous = match delimiter(tree, id, texts) {
            Some((_, Role::Open)) => {
                set(marks, id, Mark::Stacked(top));
                top = id;
                Previous::Operator
            }
            Some((close, Role::Close)) => {
                if top != 0 && family(top).is_some_and(|open| closes(open, close)) {
                    top = pop(tree, marks, top, id);
                    set(marks, id, Mark::Closes);
                } else if let Some(table) = preceding.filter(|&table| is_table(tree, table)) {
                    set(marks, table, Mark::Surrounded(id));
                }
                Previous::Operand
            }
            Some((bar, Role::Either)) => {
                bars = true;
                // A bar with a script only closes.
                let closes_only = is_scripted(tree, id);
                if let Some(opens) = counted.opens(tree, row, bar, texts) {
                    if opens && closes_only {
                        set(marks, id, Mark::Within(top));
                        Previous::Operand
                    } else if opens {
                        set(marks, id, Mark::Stacked(top));
                        top = id;
                        Previous::Operator
                    } else {
                        if top != 0 && family(top) == Some(bar) {
                            top = pop(tree, marks, top, id);
                            set(marks, id, Mark::Closes);
                        } else {
                            set(marks, id, Mark::Within(top));
                        }
                        Previous::Operand
                    }
                } else if previous != Previous::Operand && closes_only {
                    set(marks, id, Mark::Within(top));
                    Previous::Operand
                } else if previous != Previous::Operand {
                    set(marks, id, Mark::Stacked(top));
                    top = id;
                    Previous::Operator
                } else if top != 0 && family(top) == Some(bar) {
                    top = pop(tree, marks, top, id);
                    set(marks, id, Mark::Closes);
                    Previous::Operand
                } else {
                    set(marks, id, Mark::Within(top));
                    Previous::Operator
                }
            }
            None => match tree.kind(id) {
                Kind::Token(Token {
                    class: Class::Operator(_),
                    ..
                }) => Previous::Operator,
                _ => Previous::Operand,
            },
        };
    }
    while top != 0 {
        let below = match mark(marks, top) {
            Mark::Stacked(below) => below,
            _ => 0,
        };
        let embraced = embrace(tree, row, top, marks, texts);
        set(marks, top, embraced);
        top = below;
    }
    if bars {
        settle_bars(tree, row, context);
    }
}

/// What an opening delimiter without a partner is marked as: a delimiter
/// directly before a table opens a fence around that table, which ends
/// where the table does, or at the closing delimiter without a partner
/// that directly follows it; any other stays as written.
fn embrace(tree: &Tree, row: NodeId, open: NodeId, marks: &mut [Mark], texts: Texts) -> Mark {
    let table = tree.end(open);
    if !matches!(delimiter(tree, open, texts), Some((_, Role::Open)))
        || table >= tree.end(row)
        || !is_table(tree, table)
    {
        return Mark::None;
    }
    match mark(marks, table) {
        Mark::Surrounded(close) => {
            set(marks, table, Mark::None);
            Mark::Opens(close)
        }
        _ => Mark::Embraces(tree.end(table)),
    }
}

fn is_table(tree: &Tree, id: NodeId) -> bool {
    matches!(tree.kind(id), Kind::Table { .. })
}

/// The bars of a row that pair by counting. A bar of one kind opens and
/// closes with the same character, so a bar after an operand is either
/// the end of a pair or an opening bar that follows an operand, as in
/// `a|x|`. The bars of a kind pair by counting when the row has an even
/// number of them and pairing them in order, the first with the second,
/// the third with the fourth, leaves in every pair content that is not
/// empty, whose brackets pair among themselves, and that neither starts
/// nor ends with an infix operator: one the dictionary lists in no form
/// that can start, or end, an item. Then each bar of the kind opens or
/// closes by its place in the count, wherever it stands; any other bars
/// follow the position rules.
#[derive(Default)]
struct Counted {
    /// For the bar kind and the double bar kind: whether the row has
    /// been examined, whether its bars pair by counting, and whether the
    /// next one opens.
    state: [(bool, bool, bool); 2],
}

/// The deepest nesting of brackets inside a pair of bars that is
/// examined. A row with deeper nesting does not pair by counting.
const MAX_NESTING: usize = 16;

impl Counted {
    /// Whether the next bar of kind `bar` opens a pair, or closes one;
    /// none when the bars of that kind do not pair by counting.
    fn opens(&mut self, tree: &Tree, row: NodeId, bar: Family, texts: Texts) -> Option<bool> {
        let index = usize::from(bar == Family::DoubleBar);
        let (examined, counts, opens) = self.state.get_mut(index)?;
        if !*examined {
            *examined = true;
            *counts = pairs_in_order(tree, row, bar, texts);
            *opens = true;
        }
        let result = (*counts).then_some(*opens);
        *opens = !*opens;
        result
    }
}

/// Whether the bars of kind `bar` among the children of `row` pair by
/// counting; see [`Counted`].
fn pairs_in_order(tree: &Tree, row: NodeId, bar: Family, texts: Texts) -> bool {
    let mut inside = false;
    let mut pairs = 0_usize;
    let mut content = Content::default();
    for id in tree.children(row) {
        match delimiter(tree, id, texts) {
            Some((family, Role::Either)) if family == bar => {
                if inside && !content.is_proper(tree, texts) {
                    return false;
                }
                inside = !inside;
                pairs += usize::from(!inside);
                content = Content::default();
            }
            _ if inside && !content.add(tree, id, texts) => return false,
            _ => {}
        }
    }
    pairs > 0 && !inside
}

/// What stands between a pair of bars, as far as pairing by counting
/// looks at it.
#[derive(Default)]
struct Content {
    first: Option<NodeId>,
    last: Option<NodeId>,
    filled: bool,
    open: usize,
    families: [Option<Family>; MAX_NESTING],
}

impl Content {
    /// Adds the next item. Returns false when its bracket cannot belong
    /// to the pair: a closing bracket that closes nothing inside the
    /// pair, or brackets nested too deeply to follow.
    fn add(&mut self, tree: &Tree, id: NodeId, texts: Texts) -> bool {
        self.first.get_or_insert(id);
        self.last = Some(id);
        self.filled |= !tree.is_empty(id);
        match delimiter(tree, id, texts) {
            Some((family, Role::Open)) => {
                let Some(slot) = self.families.get_mut(self.open) else {
                    return false;
                };
                *slot = Some(family);
                self.open += 1;
                true
            }
            Some((close, Role::Close)) => {
                let Some(open) = self
                    .open
                    .checked_sub(1)
                    .and_then(|below| self.families.get(below))
                    .copied()
                    .flatten()
                else {
                    return false;
                };
                self.open -= 1;
                closes(open, close)
            }
            _ => true,
        }
    }

    /// Whether the content is a proper one for a pair: not empty, with
    /// its brackets closed, and without an infix operator at either end.
    fn is_proper(&self, tree: &Tree, texts: Texts) -> bool {
        let infix_at = |id: Option<NodeId>, form| {
            id.is_some_and(|id| match tree.kind(id) {
                Kind::Token(Token {
                    class: Class::Operator(_),
                    text,
                    ..
                }) => {
                    let text = texts.get(text);
                    !text.is_empty() && classify(text).is_none() && !tables::forms(text).has(form)
                }
                _ => false,
            })
        };
        self.filled
            && self.open == 0
            && !infix_at(self.first, Form::Prefix)
            && !infix_at(self.last, Form::Postfix)
    }
}

/// Closes the open delimiter `open` with `close`, and returns the open
/// delimiter below it.
fn pop(tree: &Tree, marks: &mut [Mark], open: NodeId, close: NodeId) -> NodeId {
    let below = match mark(marks, open) {
        Mark::Stacked(below) => below,
        _ => 0,
    };
    set(marks, open, Mark::Opens(close));
    // A column of left-aligned lines that is all the pair holds.
    let table = tree.end(open);
    if tree.end(table) == close && is_left_lines(tree, table) {
        set(marks, table, Mark::Fenced);
    }
    below
}

/// Whether node `id` is a table of equations with one column of
/// left-aligned lines, which a fence around it makes a matrix: the lines
/// stand in the brackets as they are, with no empty left-hand side.
fn is_left_lines(tree: &Tree, id: NodeId) -> bool {
    matches!(
        tree.kind(id),
        Kind::Table {
            role: TableRole::Equations,
            layout,
            ..
        } if matches!(tree.columns(layout), [column] if column.align == Align::Left)
    )
}

/// Gives each bar of `row` that has no partner the form its place
/// among its siblings gives it. A bar between two items inside braces
/// is infix, which the writers set apart as a bar between items, as in
/// the set `{x | x > 0}`, unless its source sets it as an ordinary
/// symbol. Any other bar is postfix after an item and
/// prefix elsewhere, so that the writers write it as a plain bar.
fn settle_bars(tree: &Tree, row: NodeId, context: &mut Context) {
    let Context {
        input,
        scratch,
        marks,
        ..
    } = &mut *context;
    let texts = Texts {
        input,
        scratch: scratch.as_str(),
    };
    let mut previous: Option<NodeId> = None;
    let mut children = tree.children(row).peekable();
    while let Some(id) = children.next() {
        // A bar whose form its source states keeps it.
        let lone = matches!(delimiter_of(tree.kind(id), texts), Some((_, Role::Either)))
            && matches!(mark(marks, id), Mark::None | Mark::Within(_))
            && !has_stated_form(tree, id);
        if lone {
            let after_operand = previous.is_some_and(|p| is_operand(tree, p, marks, texts));
            let before_item = children.peek().is_some_and(|&n| {
                is_operand(tree, n, marks, texts) || is_opener(tree, n, marks, texts)
            });
            let between = after_operand && before_item;
            let form = if between
                && (is_relation_bar(tree, id, texts)
                    || (in_braces(tree, row, id, marks, texts) && !is_ordinary(tree, id)))
            {
                Form::Infix
            } else if after_operand {
                Form::Postfix
            } else {
                Form::Prefix
            };
            // The dictionary lists the divides sign in infix form only,
            // so it takes the spaces of a bar in any other form here.
            if current_form(tree, id) != Some(form)
                || (is_relation_bar(tree, id, texts) && form != Form::Infix)
            {
                set(marks, id, Mark::Lone(form));
            }
        }
        previous = Some(id);
    }
}

/// Whether the innermost fence around the bar at `id` is a fence of
/// braces: the innermost pair among the delimiters of `row` that
/// holds the bar, or else the fence that `row` is the content of.
fn in_braces(tree: &Tree, row: NodeId, id: NodeId, marks: &[Mark], texts: Texts) -> bool {
    match mark(marks, id) {
        Mark::Within(open) if matches!(mark(marks, open), Mark::Opens(_)) => {
            delimiter(tree, open, texts).is_some_and(|(family, _)| family == Family::Brace)
        }
        _ => mark(marks, row) == Mark::Braces,
    }
}

/// Whether the token at `id` is an operator that its source sets as an
/// ordinary symbol, as TeX sets `|`.
fn is_ordinary(tree: &Tree, id: NodeId) -> bool {
    matches!(
        tree.kind(id),
        Kind::Token(Token {
            class: Class::Operator(operator),
            ..
        }) if operator.stated.contains(Stated::ORDINARY)
    )
}

fn is_relation_bar(tree: &Tree, id: NodeId, texts: Texts) -> bool {
    matches!(tree.kind(id), Kind::Token(Token { text, .. }) if plain_bar(texts.get(text)) != texts.get(text))
}

fn has_stated_form(tree: &Tree, id: NodeId) -> bool {
    matches!(
        tree.kind(id),
        Kind::Token(Token {
            class: Class::Operator(operator),
            ..
        }) if operator.stated.contains(Stated::FORM)
    )
}

fn current_form(tree: &Tree, id: NodeId) -> Option<Form> {
    match tree.kind(id) {
        Kind::Token(Token {
            class: Class::Operator(operator),
            ..
        }) => Some(operator.form),
        _ => None,
    }
}

/// Whether the node is something an operator can act on: anything but
/// an operator that is not the end of a pair.
fn is_operand(tree: &Tree, id: NodeId, marks: &[Mark], texts: Texts) -> bool {
    match tree.kind(id) {
        Kind::Token(Token {
            class: Class::Operator(_),
            ..
        }) => {
            matches!(delimiter(tree, id, texts), Some((_, Role::Close)))
                || mark(marks, id) == Mark::Closes
        }
        _ => true,
    }
}

fn is_opener(tree: &Tree, id: NodeId, marks: &[Mark], texts: Texts) -> bool {
    matches!(delimiter(tree, id, texts), Some((_, Role::Open)))
        || matches!(mark(marks, id), Mark::Opens(_))
}

/// Whether the delimiter at `id` stretches. A bar between items has no
/// stretching in the dictionary, but a bar that delimits a fence does.
/// An operator that its source sets as an ordinary symbol, as TeX sets
/// `|`, never stretches.
fn stretchy(tree: &Tree, id: NodeId, opening: bool, texts: Texts) -> bool {
    let Kind::Token(Token {
        class: Class::Operator(operator),
        text,
        ..
    }) = tree.kind(id)
    else {
        return false;
    };
    let side = if opening { Form::Prefix } else { Form::Postfix };
    let bar = matches!(
        classify(texts.get(text)),
        Some((Family::Bar | Family::DoubleBar, Role::Either))
    );
    if operator.stated.contains(Stated::ORDINARY) {
        return false;
    }
    let entry = plain_bar(texts.get(text));
    operator.properties.contains(OperatorProperties::STRETCHY)
        || (bar
            && (operator.form == Form::Infix || entry != texts.get(text))
            && tables::operator(entry, side)
                .is_some_and(|entry| entry.properties.contains(OperatorProperties::STRETCHY)))
}

/// The operator of `token` in another form: its properties stay, its
/// spaces are the dictionary's for the form, and the form stays whatever
/// row the operator is moved to.
fn operator_in(text: &str, form: Form, token: Token) -> Operator {
    let entry = plain_bar(text);
    let (space_before, space_after) = tables::operator(entry, form)
        .map_or((0, 0), |entry| (entry.space_before, entry.space_after));
    match token.class {
        Class::Operator(operator) => Operator {
            form,
            properties: operator
                .properties
                .without(OperatorProperties::DICTIONARY_SPACING),
            space_before,
            space_after,
            stated: operator.stated.union(Stated::FORM),
            ..operator
        },
        _ => Operator {
            form,
            properties: OperatorProperties::NONE,
            space_before,
            space_after,
            stated: Stated::FORM,
            size: 0,
        },
    }
}
