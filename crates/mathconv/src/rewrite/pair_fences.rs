//! Pairs the bracket operators of a row into `Fence` nodes and settles
//! the form of every vertical bar that stays without a partner.
//!
//! A row is scanned once, when the walker reaches it, with a stack of
//! open delimiters threaded through the marks of their nodes, so the
//! work is linear in the length of the row.

use super::{Action, Context, Rule};
use crate::tables;
use crate::tree::{Class, Form, Kind, NodeId, Operator, OperatorProperties, Texts, Token, Tree};

pub const RULE: Rule = Rule {
    name: "pair-fences",
    applies,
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
    /// A bar without a partner, with the form it has among its siblings.
    Lone(Form),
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

fn classify(text: &str) -> Option<(Family, Role)> {
    Some(match text {
        "(" => (Family::Round, Role::Open),
        ")" => (Family::Round, Role::Close),
        "[" => (Family::Square, Role::Open),
        "]" => (Family::Square, Role::Close),
        "{" => (Family::Brace, Role::Open),
        "}" => (Family::Brace, Role::Close),
        "\u{27e8}" => (Family::Angle, Role::Open),
        "\u{27e9}" => (Family::Angle, Role::Close),
        "\u{2308}" => (Family::Ceiling, Role::Open),
        "\u{2309}" => (Family::Ceiling, Role::Close),
        "\u{230a}" => (Family::Floor, Role::Open),
        "\u{230b}" => (Family::Floor, Role::Close),
        "|" => (Family::Bar, Role::Either),
        "\u{2016}" => (Family::DoubleBar, Role::Either),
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

fn applies(tree: &Tree, context: &Context) -> bool {
    tree.ids()
        .any(|id| delimiter(tree, id, context.texts()).is_some())
}

fn visit(tree: &Tree, id: NodeId, context: &mut Context) -> Action {
    match tree.kind(id) {
        Kind::Row | Kind::Unknown => {
            scan(tree, id, context);
            Action::Keep
        }
        Kind::Token(token) => match mark(context.marks, id) {
            Mark::Opens(close) => Action::Enclose {
                node: Kind::Fence {
                    stretchy: stretchy(tree, id, true, context.texts())
                        && stretchy(tree, close, false, context.texts()),
                },
                close,
            },
            Mark::Lone(form) => Action::Replace(Kind::Token(Token {
                class: Class::Operator(operator_in(context.texts().get(token.text), form, token)),
                ..token
            })),
            _ => Action::Keep,
        },
        _ => Action::Keep,
    }
}

/// The family and role of the delimiter at `id`, when it is one.
fn delimiter(tree: &Tree, id: NodeId, texts: Texts) -> Option<(Family, Role)> {
    match tree.kind(id) {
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
/// closing delimiter stays as written. A bar opens at the start of the
/// row or after an operator, closes the bar on top of the stack when it
/// follows an operand, and is otherwise lone. Open delimiters left on
/// the stack at the end of the row stay as written.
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
    let size = usize::try_from(tree.next_id()).unwrap_or(0);
    if marks.len() < size {
        marks.resize(size, Mark::None);
    }
    let family = |id| delimiter(tree, id, texts).map(|(family, _)| family);
    let mut top: NodeId = 0;
    let mut previous = Previous::Start;
    let mut bars = false;
    for id in tree.children(row) {
        previous = match delimiter(tree, id, texts) {
            Some((_, Role::Open)) => {
                set(marks, id, Mark::Stacked(top));
                top = id;
                Previous::Operator
            }
            Some((close, Role::Close)) => {
                if top != 0 && family(top).is_some_and(|open| closes(open, close)) {
                    top = pop(marks, top, id);
                    set(marks, id, Mark::Closes);
                }
                Previous::Operand
            }
            Some((bar, Role::Either)) => {
                bars = true;
                if previous != Previous::Operand {
                    set(marks, id, Mark::Stacked(top));
                    top = id;
                    Previous::Operator
                } else if top != 0 && family(top) == Some(bar) {
                    top = pop(marks, top, id);
                    set(marks, id, Mark::Closes);
                    Previous::Operand
                } else {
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
        set(marks, top, Mark::None);
        top = below;
    }
    if bars {
        settle_bars(tree, row, context);
    }
}

/// Closes the open delimiter `open` with `close`, and returns the open
/// delimiter below it.
fn pop(marks: &mut [Mark], open: NodeId, close: NodeId) -> NodeId {
    let below = match mark(marks, open) {
        Mark::Stacked(below) => below,
        _ => 0,
    };
    set(marks, open, Mark::Opens(close));
    below
}

/// Gives each bar of `row` that has no partner the form its place
/// among its siblings gives it: infix between two items, which the
/// writers set apart as a bar between items, and prefix or postfix
/// otherwise.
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
        let lone = matches!(delimiter(tree, id, texts), Some((_, Role::Either)))
            && mark(marks, id) == Mark::None;
        if lone {
            let after_operand = previous.is_some_and(|p| is_operand(tree, p, marks, texts));
            let before_item = children.peek().is_some_and(|&n| {
                is_operand(tree, n, marks, texts) || is_opener(tree, n, marks, texts)
            });
            let form = if after_operand && before_item {
                Form::Infix
            } else if after_operand {
                Form::Postfix
            } else {
                Form::Prefix
            };
            if current_form(tree, id) != Some(form) {
                set(marks, id, Mark::Lone(form));
            }
        }
        previous = Some(id);
    }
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
    let bar = matches!(classify(texts.get(text)), Some((Family::Bar, Role::Either)));
    operator.properties.contains(OperatorProperties::STRETCHY)
        || (bar
            && operator.form == Form::Infix
            && tables::operator(texts.get(text), side)
                .is_some_and(|entry| entry.properties.contains(OperatorProperties::STRETCHY)))
}

/// The operator of `token` in another form: its properties stay, its
/// spaces are the dictionary's for the form.
fn operator_in(text: &str, form: Form, token: Token) -> Operator {
    let (space_before, space_after) = tables::operator(text, form)
        .map_or((0, 0), |entry| (entry.space_before, entry.space_after));
    let properties = match token.class {
        Class::Operator(operator) => operator.properties,
        _ => OperatorProperties::NONE,
    };
    Operator {
        form,
        properties,
        space_before,
        space_after,
        form_fixed: false,
    }
}
