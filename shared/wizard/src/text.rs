//! Messages with places to fill in.

/// Fills the `%s` and `%d` of a message, in order.
pub fn fill(message: &str, values: &[&str]) -> String {
    let mut out = String::new();
    let mut values = values.iter();
    let mut rest = message;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        let kind = rest[at + 1..].chars().next();
        match kind {
            Some('s' | 'd') => out.push_str(values.next().unwrap_or(&"")),
            Some('%') => out.push('%'),
            _ => {
                out.push('%');
                rest = &rest[at + 1..];
                continue;
            }
        }
        rest = &rest[at + 2..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_are_filled_in_order() {
        assert_eq!(
            fill("(at %s, %s)", &["Berlin", "Germany"]),
            "(at Berlin, Germany)"
        );
        assert_eq!(fill("%d%% of %x", &["5"]), "5% of %x");
    }
}
