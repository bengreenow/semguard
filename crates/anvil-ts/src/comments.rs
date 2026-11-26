//! Comments as facts, for rules about what comments say.
//!
//! - `ts:comment(C, Kind, Text, File, Line)`: each comment, by its kind: `line` (`//`),
//!   `block` (`/* */`) or `doc` (`/** */`). Its text is without its delimiters, nor a
//!   block's leading `*`s, trimmed.
//! - `ts:comment_word(C, Word)`: the words of its text ([`anvil_graph::words`]).
//! - `ts:comment_code_word(C, Word)`: for a comment on lines of its own, with no other
//!   comment right above or below it, the words of the first line of the code it leads,
//!   outside strings ([`anvil_graph::code_words`]). A comment all of whose words but
//!   filler are among these says what the code already does. A paragraph of `//` lines
//!   is several comments, the last of which would say little alone: none leads code.

use oxc_ast::ast::Comment;

use crate::cx::Cx;

/// The facts of every comment of the file.
pub(crate) fn file(cx: &mut Cx<'_, '_>) {
    let path = cx.ids.path().to_owned();
    let source = cx.source();
    let comments = &cx.nodes.program().comments;
    for (n, comment) in comments.iter().enumerate() {
        let id = format!("{path}~c{n}");
        let text = text(
            comment.content_span().source_text(source),
            comment.is_block(),
        );
        cx.put_at("ts:comment", &[&id, kind(comment), &text], comment.span);
        for word in anvil_graph::words(&text) {
            cx.put("ts:comment_word", &[&id, &word]);
        }
        if let Some(code) = code_led(source, comment).filter(|_| alone(source, comments, n)) {
            for word in anvil_graph::code_words(code) {
                cx.put("ts:comment_code_word", &[&id, &word]);
            }
        }
    }
}

fn kind(comment: &Comment) -> &'static str {
    if comment.is_jsdoc() {
        "doc"
    } else if comment.is_block() {
        "block"
    } else {
        "line"
    }
}

/// A comment's text: a block's lines without the `*` that starts them, trimmed.
fn text(content: &str, block: bool) -> String {
    if !block {
        return content.trim().to_owned();
    }
    let lines: Vec<&str> = content
        .lines()
        .map(|line| line.trim().trim_start_matches('*').trim())
        .collect();
    lines.join("\n").trim().to_owned()
}

/// Whether the comment at `n` is alone: no other comment leads what it leads, nor ends
/// right before it with nothing but whitespace between.
fn alone(source: &str, comments: &[Comment], n: usize) -> bool {
    let comment = &comments[n];
    let leads_alone = comments
        .iter()
        .filter(|other| other.attached_to == comment.attached_to)
        .count()
        == 1;
    let follows = n.checked_sub(1).is_some_and(|previous| {
        let end = comments[previous].span.end as usize;
        source[end..comment.span.start as usize].trim().is_empty()
    });
    leads_alone && !follows
}

/// The first line of the code `comment` leads, if it's on lines of its own: nothing but
/// whitespace before it on its line, and the code on a later line.
fn code_led<'a>(source: &'a str, comment: &Comment) -> Option<&'a str> {
    if !comment.is_leading() {
        return None;
    }
    let before = &source[..comment.span.start as usize];
    let own_line = before
        .trim_end_matches([' ', '\t'])
        .chars()
        .last()
        .is_none_or(|c| c == '\n');
    let at = comment.attached_to as usize;
    let between = source.get(comment.span.end as usize..at)?;
    if !own_line || !between.contains('\n') {
        return None;
    }
    let rest = &source[at..];
    let end = rest.find('\n').unwrap_or(rest.len());
    Some(&rest[..end])
}
