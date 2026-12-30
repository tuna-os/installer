//! How the lists of languages and layouts find what is typed.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

fn folded(text: &str) -> String {
    let text = text.to_lowercase();
    text.nfkd().filter(|c| !is_combining_mark(*c)).collect()
}

/// Words in lower case, without accents and punctuation.
pub fn normalize(text: &str) -> String {
    let words = folded(text).replace(|c: char| !c.is_alphanumeric(), " ");
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The letters and digits only: `de_DE.UTF-8` is `dedeutf8`.
pub fn compact(text: &str) -> String {
    folded(text)
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// Whether every word typed is somewhere in `text`.
pub fn has_words(text: &str, query: &str) -> bool {
    query.split(' ').all(|word| text.contains(word))
}

/// How good a match is, best first.
pub type Rank = (u8, u8);

/// The rows that match, the best first; rows that match as well stay in order.
pub fn ranked(count: usize, rank: impl Fn(usize) -> Option<Rank>) -> Vec<usize> {
    let mut found: Vec<_> = (0..count).filter_map(|i| Some((rank(i)?, i))).collect();
    found.sort();
    found.into_iter().map(|(_, i)| i).collect()
}
