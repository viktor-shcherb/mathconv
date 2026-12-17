//! Recognises function names: an upright identifier that spells a known
//! function name, any other upright identifier that function application
//! follows, alone or with the scripts or limits it is the base of, and a
//! run of one-letter identifiers
//! that spells a known function name with function application after it.
//! The function application itself stays for the rule that drops
//! invisible operators, except at the end of a token's own text, where
//! this rule removes it. A known name that is also a common unit, such as
//! `min`, needs more: it is a function name only when function
//! application follows, it is the base of a script or of an under and
//! over construct, or an opening bracket or fence follows it.

use super::{Action, Context, Mark, Reach, Rule, Scope};
use crate::tables;
use crate::tree::{
    Class, FUNCTION_APPLICATION, Features, Kind, Kinds, NodeId, TextRef, Texts, Token, Tree,
    Variant,
};

pub const RULE: Rule = Rule {
    name: "recognise-function-names",
    // LaTeX states function names with their commands, and draws a name
    // in `\mathrm` with other spaces.
    scope: Scope::Formats {
        sources: &["mathml"],
        targets: &[],
    },
    reach: Reach::Row,
    needs: Features::UPRIGHT_LETTER
        .union(Features::FUNCTION_WORD)
        .union(Features::FUNCTION_APPLICATION),
    kinds: Kinds::TOKEN,
    changes,
    visit,
};

/// The longest known function name, in letters.
const LONGEST_NAME: usize = 6;

fn changes(tree: &Tree, id: NodeId, kind: Kind, texts: Texts) -> bool {
    let Kind::Token(token) = kind else {
        return false;
    };
    if !is_candidate(token.class) {
        return false;
    }
    let text = texts.get(token.text);
    // Function application, alone or at the end of a name, is three
    // bytes, and a known name has two letters.
    let named = text.len() >= 2
        && (text.ends_with(FUNCTION_APPLICATION)
            || (token.variant == Variant::Normal
                && (tables::is_function_name(text) || is_spaced_name(text))));
    if named {
        return true;
    }
    let applied = tree.features().meets(Features::FUNCTION_APPLICATION);
    let upright = token.variant == Variant::Normal;
    let letter = token.class == Class::Identifier
        && (upright || token.variant == Variant::Italic)
        && matches!(text.as_bytes(), [byte] if byte.is_ascii_alphabetic());
    // Function application after an upright word, or after the script
    // it is the base of, applies it. A run of one-letter identifiers that
    // function application follows is a name, and without it a run that
    // starts with an upright letter that another letter, or a script on
    // one, follows.
    (applied
        && upright
        && text.bytes().all(|byte| byte.is_ascii_alphabetic())
        && (is_application(tree, tree.end(id), texts) || is_applied_base(tree, id, texts)))
        || (letter
            && ((upright
                && (self::letter(tree, id.saturating_add(1), texts).is_some()
                    || matches!(tree.kind(id.saturating_add(1)), Kind::Script { .. })))
                || (applied && applied_run(tree, id, texts))))
}

/// Whether node `id` starts a run of one-letter identifiers, no longer
/// than a known name, that function application follows.
fn applied_run(tree: &Tree, id: NodeId, texts: Texts) -> bool {
    let mut next = id;
    for _ in 0..LONGEST_NAME {
        if letter(tree, next, texts).is_none() {
            return next > id && is_application(tree, next, texts);
        }
        next = next.saturating_add(1);
    }
    is_application(tree, next, texts)
}

fn visit(tree: &Tree, id: NodeId, kind: Kind, context: &mut Context) -> Action {
    let Kind::Token(token) = kind else {
        return Action::Keep;
    };
    if !is_candidate(token.class) {
        return Action::Keep;
    }
    if let Mark::NameFrom(first) = mark_of(context, id) {
        return Action::Replace(function_name(joined_name(tree, first, id, context)));
    }
    let text = context.texts().get(token.text);
    // Function application at the end of the text applies the name.
    let (name_ref, name, applied) = match text.strip_suffix(FUNCTION_APPLICATION) {
        Some(head) if !head.is_empty() => (token.text.slice(0, head.len()), head, true),
        _ => (
            token.text,
            text,
            is_application_after(tree, context) || is_applied_base(tree, id, context.texts()),
        ),
    };
    if token.variant == Variant::Normal && is_spaced_name(name) {
        // Words that spell a known name without their spaces are that
        // name; others keep the spaces of the name that an author sets.
        let mut letters = [0_u8; 2 * LONGEST_NAME];
        let mut count = 0;
        for letter in name.bytes().filter(u8::is_ascii_alphabetic) {
            if let Some(slot) = letters.get_mut(count) {
                *slot = letter;
            }
            count += 1;
        }
        if let Some(joined) = letters
            .get(..count)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .filter(|joined| tables::is_function_name(joined))
        {
            let start = context.scratch.len();
            context.scratch.push_str(joined);
            return Action::Replace(function_name(TextRef::scratch(
                start,
                context.scratch.len(),
            )));
        }
        return if applied || is_base(tree, id) {
            Action::Replace(function_name(name_ref))
        } else {
            Action::Keep
        };
    }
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
    tables::is_function_name(name)
        && (!tables::is_unit_name(name)
            || is_base(tree, id)
            || opens_after(tree, context)
            || scripted_after(tree, context)
            || follows_arg(tree, context))
}

/// Whether the node after the visited one is a script on an empty base,
/// as `LaTeXML` writes the limits of `\min_x`.
fn scripted_after(tree: &Tree, context: &Context) -> bool {
    let after = &context.neighbours.after;
    after.start < after.end
        && matches!(tree.kind(after.start), Kind::Script { left_pairs: 0, .. })
        && tree
            .children(after.start)
            .next()
            .is_some_and(|base| tree.is_empty(base))
}

/// Whether the node before the visited one is `arg`, which `min` and
/// `max` complete into one name.
fn follows_arg(tree: &Tree, context: &Context) -> bool {
    context.neighbours.before.is_some_and(|before| {
        matches!(tree.kind(before), Kind::Token(token)
            if is_candidate(token.class) && context.texts().get(token.text).trim_end_matches(FUNCTION_APPLICATION) == "arg")
    })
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
    after.start < after.end && opens_at(tree, after.start, context)
}

/// Whether node `id` is a fence or an opening bracket.
fn opens_at(tree: &Tree, id: NodeId, context: &Context) -> bool {
    match tree.kind(id) {
        Kind::Fence { .. } => true,
        Kind::Token(token) => matches!(context.texts().get(token.text), "(" | "[" | "{"),
        _ => false,
    }
}

/// Whether the text is words of ASCII letters that space characters
/// separate, as `arg max` is.
fn is_spaced_name(text: &str) -> bool {
    // A space character is the ASCII space or not ASCII at all.
    if !text.bytes().any(|byte| byte == b' ' || !byte.is_ascii()) {
        return false;
    }
    let is_space = |c: char| tables::space_character_width(c).is_some();
    text.starts_with(|c: char| c.is_ascii_alphabetic())
        && text.ends_with(|c: char| c.is_ascii_alphabetic())
        && text.contains(is_space)
        && text.chars().all(|c| c.is_ascii_alphabetic() || is_space(c))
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
    after.start < after.end && is_application(tree, after.start, context.texts())
}

/// Whether node `id` is the base of a script or of an under and over
/// construct that function application follows, as in `sinh²⁡x`.
fn is_applied_base(tree: &Tree, id: NodeId, texts: Texts) -> bool {
    is_base(tree, id) && is_application(tree, tree.end(id - 1), texts)
}

fn is_application(tree: &Tree, id: NodeId, texts: Texts) -> bool {
    matches!(tree.kind(id), Kind::Token(token)
        if texts.get(token.text).chars().eq([FUNCTION_APPLICATION]))
}

/// The letter of a one-letter identifier that is not styled, and
/// whether it is upright.
fn letter(tree: &Tree, id: NodeId, texts: Texts) -> Option<(u8, bool)> {
    let Kind::Token(token) = tree.kind(id) else {
        return None;
    };
    let text = texts.get(token.text);
    match (token.class, token.variant, text.as_bytes()) {
        (Class::Identifier, Variant::Italic | Variant::Normal, [letter])
            if letter.is_ascii_alphabetic() =>
        {
            Some((*letter, token.variant == Variant::Normal))
        }
        _ => None,
    }
}

/// Joins the run of one-letter identifiers that starts at the visited
/// node when the whole run spells a known function name and the markup
/// applies it: function application follows the run, or, when the
/// letters are upright, an opening bracket or fence follows it, or the
/// last letter carries a script. In the last case the letters before it
/// are left out, and the last letter becomes the name.
fn join_letters(tree: &Tree, id: NodeId, context: &mut Context) -> Option<Action> {
    let (first, mut upright) = letter(tree, id, context.texts())?;
    if let Some(before) = context.neighbours.before
        && letter(tree, before, context.texts()).is_some()
    {
        return None;
    }
    let mut letters = [first; LONGEST_NAME];
    let mut count = 1;
    let after = context.neighbours.after.clone();
    let mut next = after.start;
    while next < after.end && !is_application(tree, next, context.texts()) {
        let Some((letter, is_upright)) = letter(tree, next, context.texts()) else {
            break;
        };
        *letters.get_mut(count)? = letter;
        upright &= is_upright;
        count += 1;
        next = tree.end(next);
    }
    if next >= after.end {
        return None;
    }
    let applied = is_application(tree, next, context.texts());
    let scripted = (upright && !applied)
        .then(|| scripted_letter(tree, next, context))
        .flatten();
    if let Some((letter, base)) = scripted {
        *letters.get_mut(count)? = letter;
        let name = std::str::from_utf8(letters.get(..=count)?).ok()?;
        if !tables::is_function_name(name) {
            return None;
        }
        set_mark(context, base, Mark::NameFrom(id));
        return Some(Action::Join {
            kind: Kind::Row,
            until: next,
        });
    }
    let name = std::str::from_utf8(letters.get(..count)?).ok()?;
    let opens = upright && opens_at(tree, next, context);
    if !tables::is_function_name(name) || !(applied || opens) {
        return None;
    }
    let start = context.scratch.len();
    context.scratch.push_str(name);
    Some(Action::Join {
        kind: function_name(TextRef::scratch(start, context.scratch.len())),
        until: next,
    })
}

/// The letter that is the base of the script at `id`, which has
/// right scripts only, and the node of the letter, when it is upright.
fn scripted_letter(tree: &Tree, id: NodeId, context: &Context) -> Option<(u8, NodeId)> {
    let Kind::Script {
        left_pairs: 0,
        right_pairs,
    } = tree.kind(id)
    else {
        return None;
    };
    let base = tree.children(id).next()?;
    match letter(tree, base, context.texts())? {
        (letter, true) if right_pairs > 0 => Some((letter, base)),
        _ => None,
    }
}

/// The name that the upright letters spell from `first` to the script
/// whose base is the letter at `last`.
fn joined_name(tree: &Tree, first: NodeId, last: NodeId, context: &mut Context) -> TextRef {
    let mut name = [0_u8; LONGEST_NAME];
    let mut count = 0;
    let mut id = first;
    while id < last.saturating_sub(1) {
        if let Some((letter, _)) = letter(tree, id, context.texts())
            && let Some(slot) = name.get_mut(count)
        {
            *slot = letter;
            count += 1;
        }
        id = tree.end(id);
    }
    if let Some((letter, _)) = letter(tree, last, context.texts())
        && let Some(slot) = name.get_mut(count)
    {
        *slot = letter;
        count += 1;
    }
    let start = context.scratch.len();
    if let Some(text) = name
        .get(..count)
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
    {
        context.scratch.push_str(text);
    }
    TextRef::scratch(start, context.scratch.len())
}

fn set_mark(context: &mut Context, id: NodeId, mark: Mark) {
    if let Ok(index) = usize::try_from(id) {
        if context.marks.len() <= index {
            context.marks.resize(index + 1, Mark::None);
        }
        if let Some(slot) = context.marks.get_mut(index) {
            *slot = mark;
        }
    }
}

fn mark_of(context: &Context, id: NodeId) -> Mark {
    usize::try_from(id)
        .ok()
        .and_then(|index| context.marks.get(index))
        .copied()
        .unwrap_or_default()
}
