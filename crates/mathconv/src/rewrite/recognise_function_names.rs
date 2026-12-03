//! Recognises function names: an upright identifier that spells a known
//! function name, any other upright identifier that function application
//! follows, and a run of one-letter identifiers
//! that spells a known function name with function application after it.
//! The function application itself stays for the rule that drops
//! invisible operators, except at the end of a token's own text, where
//! this rule removes it. A known name that is also a common unit, such as
//! `min`, needs more: it is a function name only when function
//! application follows, it is the base of a script or of an under and
//! over construct, or an opening bracket or fence follows it.

use super::{Action, Context, Reach, Rule};
use crate::tables;
use crate::tree::{
    Class, FUNCTION_APPLICATION, Kind, NodeId, TextRef, Texts, Token, Tree, Variant,
};

pub const RULE: Rule = Rule {
    name: "recognise-function-names",
    reach: Reach::Row,
    changes,
    visit,
};

/// The longest known function name, in letters.
const LONGEST_NAME: usize = 6;

fn changes(_: &Tree, _: NodeId, kind: Kind, texts: Texts) -> bool {
    match kind {
        Kind::Token(token) if is_candidate(token.class) => {
            let text = texts.get(token.text);
            // A name that function application follows is one letter at
            // least; a known name has two. Function application is three
            // bytes.
            (text.len() >= 2
                && (text.ends_with(FUNCTION_APPLICATION)
                    || (token.variant == Variant::Normal
                        && tables::function_command(text).is_some())))
                || (token.variant == Variant::Normal && text.len() == 1)
        }
        _ => false,
    }
}

fn visit(tree: &Tree, id: NodeId, kind: Kind, context: &mut Context) -> Action {
    let Kind::Token(token) = kind else {
        return Action::Keep;
    };
    if !is_candidate(token.class) {
        return Action::Keep;
    }
    let text = context.texts().get(token.text);
    // Function application at the end of the text applies the name.
    let (name_ref, name, applied) = match text.strip_suffix(FUNCTION_APPLICATION) {
        Some(head) if !head.is_empty() => (token.text.slice(0, head.len()), head, true),
        _ => (token.text, text, is_application_after(tree, context)),
    };
    let letters = name.bytes().all(|b| b.is_ascii_alphabetic());
    let operator = matches!(token.class, Class::Operator(_));
    if operator && !letters {
        return strip_application(token, name_ref);
    }
    if token.variant == Variant::Normal
        && letters
        && (applied || (name.len() >= 2 && is_function_use(tree, id, name, context)))
    {
        return Action::Replace(function_name(name_ref));
    }
    if name_ref != token.text {
        return strip_application(token, name_ref);
    }
    join_letters(tree, id, context).unwrap_or(Action::Keep)
}

/// The token without the function application that ends its text, which
/// `name` is the text before; the token itself when there is none.
fn strip_application(token: Token, name: TextRef) -> Action {
    if name == token.text {
        Action::Keep
    } else {
        Action::Replace(Kind::Token(Token {
            text: name,
            ..token
        }))
    }
}

/// Whether an upright name without function application is a function
/// name: a known name is, unless it is also a unit, which needs a sign
/// of use besides.
fn is_function_use(tree: &Tree, id: NodeId, name: &str, context: &Context) -> bool {
    tables::function_command(name).is_some()
        && (!tables::is_unit_name(name) || is_base(tree, id) || opens_after(tree, context))
}

/// Whether node `id` is the base of a script or of an under and over
/// construct, which stands directly before its base in the tree.
fn is_base(tree: &Tree, id: NodeId) -> bool {
    id.checked_sub(1).is_some_and(|parent| {
        matches!(tree.kind(parent), Kind::Script { .. } | Kind::UnderOver(_))
            && tree.end(parent) > id
    })
}

/// Whether the node after the visited one is a fence or an opening
/// bracket.
fn opens_after(tree: &Tree, context: &Context) -> bool {
    let after = &context.neighbours.after;
    after.start < after.end
        && match tree.kind(after.start) {
            Kind::Fence { .. } => true,
            Kind::Token(token) => {
                matches!(context.texts().get(token.text), "(" | "[" | "{")
            }
            _ => false,
        }
}

fn is_candidate(class: Class) -> bool {
    matches!(class, Class::Identifier | Class::Operator(_))
}

fn function_name(text: TextRef) -> Kind {
    Kind::Token(Token {
        class: Class::FunctionName,
        text,
        variant: Variant::Normal,
    })
}

/// Whether the node after the visited one is function application.
fn is_application_after(tree: &Tree, context: &Context) -> bool {
    let after = &context.neighbours.after;
    after.start < after.end && is_application(tree, after.start, context)
}

fn is_application(tree: &Tree, id: NodeId, context: &Context) -> bool {
    matches!(tree.kind(id), Kind::Token(token)
        if context.texts().get(token.text).chars().eq([FUNCTION_APPLICATION]))
}

/// The letter of a one-letter identifier that is not styled.
fn letter(tree: &Tree, id: NodeId, context: &Context) -> Option<u8> {
    let Kind::Token(token) = tree.kind(id) else {
        return None;
    };
    let text = context.texts().get(token.text);
    match (token.class, token.variant, text.as_bytes()) {
        (Class::Identifier, Variant::Italic | Variant::Normal, [letter])
            if letter.is_ascii_alphabetic() =>
        {
            Some(*letter)
        }
        _ => None,
    }
}

/// Joins the run of one-letter identifiers that starts at the visited
/// node when the whole run spells a known function name and function
/// application follows it.
fn join_letters(tree: &Tree, id: NodeId, context: &mut Context) -> Option<Action> {
    let first = letter(tree, id, context)?;
    if let Some(before) = context.neighbours.before
        && letter(tree, before, context).is_some()
    {
        return None;
    }
    let mut letters = [first; LONGEST_NAME];
    let mut count = 1;
    let after = context.neighbours.after.clone();
    let mut next = after.start;
    while next < after.end {
        if is_application(tree, next, context) {
            break;
        }
        *letters.get_mut(count)? = letter(tree, next, context)?;
        count += 1;
        next = tree.end(next);
    }
    let name = std::str::from_utf8(letters.get(..count)?).ok()?;
    if next >= after.end || tables::function_command(name).is_none() {
        return None;
    }
    let start = context.scratch.len();
    context.scratch.push_str(name);
    Some(Action::Join {
        kind: function_name(TextRef::scratch(start, context.scratch.len())),
        until: next,
    })
}
