//! Tokenization of command-bar text, shared by completion and caption
//! reference resolution.

/// One command token with its source span.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CommandToken {
    /// Token text with surrounding quotes and escapes removed.
    pub(super) text: String,
    /// Whether the token started inside double quotes.
    pub(super) quoted: bool,
    pub(super) start: usize,
    pub(super) end: usize,
}

/// Splits a command into whitespace-separated tokens, keeping quoted text
/// (including captions with spaces) together.
pub(super) fn command_tokens(source: &str) -> (Vec<CommandToken>, bool) {
    let mut tokens = Vec::new();
    let mut characters = source.char_indices().peekable();
    let mut trailing_space = false;
    while let Some((start, character)) = characters.next() {
        if character.is_whitespace() {
            trailing_space = true;
            continue;
        }
        trailing_space = false;
        tokens.push(next_token(start, character, &mut characters));
    }
    (tokens, trailing_space)
}

/// One token starting at `start`, advancing the source iterator past it.
fn next_token(
    start: usize,
    character: char,
    characters: &mut std::iter::Peekable<std::str::CharIndices<'_>>,
) -> CommandToken {
    if character == '"' {
        quoted_token(start, character, characters)
    } else {
        plain_token(start, character, characters)
    }
}

/// A double-quoted token, with escapes resolved and the quotes removed.
fn quoted_token(
    start: usize,
    opening: char,
    characters: &mut std::iter::Peekable<std::str::CharIndices<'_>>,
) -> CommandToken {
    let mut text = String::new();
    let mut escaped = false;
    let mut end = start + opening.len_utf8();
    for (index, character) in characters.by_ref() {
        end = index + character.len_utf8();
        if escaped {
            text.push(character);
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if character == '"' {
            break;
        } else {
            text.push(character);
        }
    }
    CommandToken {
        text,
        quoted: true,
        start,
        end,
    }
}

/// An unquoted token, ending before the next whitespace.
fn plain_token(
    start: usize,
    opening: char,
    characters: &mut std::iter::Peekable<std::str::CharIndices<'_>>,
) -> CommandToken {
    let mut text = String::new();
    text.push(opening);
    let mut end = start + opening.len_utf8();
    while let Some(&(index, character)) = characters.peek() {
        if character.is_whitespace() {
            break;
        }
        text.push(character);
        end = index + character.len_utf8();
        characters.next();
    }
    CommandToken {
        text,
        quoted: false,
        start,
        end,
    }
}
