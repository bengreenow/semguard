//! The words of a comment, or of code: what a rule compares to tell a comment that
//! restates the code it's on from one that says something the code doesn't.

/// The words of `text`, lowercased, once each, in the order they first appear: runs of
/// letters and digits, split where an identifier's case changes (`getUser` is `get` and
/// `user`; `HTTPServer` is `http` and `server`; `snake_case` is `snake` and `case`).
/// A number is a word too: `Default: 300` says something `default_width` doesn't.
#[must_use]
pub fn words(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for run in text.split(|c: char| !c.is_alphanumeric()) {
        for word in case_parts(run) {
            let word = word.to_lowercase();
            if !word.is_empty() && !found.contains(&word) {
                found.push(word);
            }
        }
    }
    found
}

/// The words of a line of code, but those in its strings: an assertion's message says
/// what a comment above it would, without the code doing it.
#[must_use]
pub fn code_words(line: &str) -> Vec<String> {
    let mut code = String::with_capacity(line.len());
    let mut quote = None;
    let mut escaped = false;
    for c in line.chars() {
        match quote {
            Some(_) if escaped => escaped = false,
            Some(_) if c == '\\' => escaped = true,
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if matches!(c, '"' | '\'' | '`') => {
                quote = Some(c);
                code.push(' ');
            }
            None => code.push(c),
        }
    }
    words(&code)
}

/// `run` split where its case changes: before an upper-case letter that follows a
/// lower-case letter or a digit, and before the last of several upper-case letters
/// when a lower-case one follows it.
fn case_parts(run: &str) -> Vec<&str> {
    let chars: Vec<(usize, char)> = run.char_indices().collect();
    let mut parts = Vec::new();
    let mut start = 0;
    for i in 1..chars.len() {
        let (at, c) = chars[i];
        let previous = chars[i - 1].1;
        let next_lower = chars.get(i + 1).is_some_and(|(_, n)| n.is_lowercase());
        let after_lower = (previous.is_lowercase() || previous.is_numeric()) && c.is_uppercase();
        let acronym_ends = previous.is_uppercase() && c.is_uppercase() && next_lower;
        if after_lower || acronym_ends {
            parts.push(&run[start..at]);
            start = at;
        }
    }
    if start < run.len() {
        parts.push(&run[start..]);
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::words;

    #[test]
    fn identifiers_split_into_their_words() {
        assert_eq!(
            words("const user = getUser(id)"),
            ["const", "user", "get", "id"]
        );
        assert_eq!(
            words("HTTPServer snake_case v2"),
            ["http", "server", "snake", "case", "v2"]
        );
        assert_eq!(
            words("Get the user, 42 times"),
            ["get", "the", "user", "42", "times"]
        );
    }

    #[test]
    fn code_words_leave_out_strings() {
        assert_eq!(
            super::code_words(r#"assert_eq!(n, 400, "Should have 400 cells");"#),
            ["assert", "eq", "n", "400"]
        );
    }
}
