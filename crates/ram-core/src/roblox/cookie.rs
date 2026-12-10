//! `.ROBLOSECURITY` values in arbitrary text (pasted, dropped, `.txt` files).

/// Upstream regex `_\|WARNING:-DO-NOT-SHARE-THIS\.--Sharing-this-…-items\.\|\w+`, without a regex engine.
pub const PREFIX: &str = "_|WARNING:-DO-NOT-SHARE-THIS.--Sharing-this-will-allow-someone-to-log-in-as-you-and-to-steal-your-ROBUX-and-items.|";

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Every match in order, duplicates included.
pub fn find_all(text: &str) -> impl Iterator<Item = &str> {
    text.match_indices(PREFIX).filter_map(move |(at, _)| {
        let tail = &text[at + PREFIX.len()..];
        let n = tail.find(|c| !is_word(c)).unwrap_or(tail.len());
        (n > 0).then(|| &text[at..at + PREFIX.len() + n])
    })
}

/// Distinct cookies in first-seen order.
pub fn extract(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in find_all(text) {
        if !out.iter().any(|x| x == c) {
            out.push(c.to_owned());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_dedupes_and_ignores_noise() {
        let a = format!("{PREFIX}AAA111");
        let b = format!("{PREFIX}B_2b");
        let text = format!("user:pass:{a}\n.ROBLOSECURITY={b}; path=/\n{a}\t{PREFIX} {PREFIX}");
        assert_eq!(find_all(&text).count(), 3);
        assert_eq!(extract(&text), vec![a, b]);
    }

    #[test]
    fn no_cookie_in_plain_text() {
        assert!(extract("alt1:hunter2\n_|WARNING:-DO-NOT-SHARE").is_empty());
    }
}
