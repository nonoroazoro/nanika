/// Maximum byte length allowed for an extension identifier (bounded for path safety).
pub const MAX_EXTENSION_ID_LEN: usize = 128;

/// Returns whether a value is a safe lowercase dot-separated (`<publisher>.<name>`) extension identity.
pub fn is_valid_extension_id(value: &str) -> bool {
    if value.is_empty() || value.len() > MAX_EXTENSION_ID_LEN {
        return false;
    }
    let mut segments = value.split('.');
    let Some(first) = segments.next() else {
        return false;
    };
    let remaining = segments.collect::<Vec<_>>();
    if remaining.is_empty() || is_windows_device_name(first) {
        return false;
    }
    std::iter::once(first)
        .chain(remaining)
        .all(is_valid_segment)
}

fn is_valid_segment(segment: &str) -> bool {
    let mut characters = segment.chars();
    matches!(characters.next(), Some('a'..='z'))
        && characters.all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
        })
        && !segment.ends_with('-')
}

fn is_windows_device_name(value: &str) -> bool {
    matches!(
        value,
        "con"
            | "prn"
            | "aux"
            | "nul"
            | "com1"
            | "com2"
            | "com3"
            | "com4"
            | "com5"
            | "com6"
            | "com7"
            | "com8"
            | "com9"
            | "lpt1"
            | "lpt2"
            | "lpt3"
            | "lpt4"
            | "lpt5"
            | "lpt6"
            | "lpt7"
            | "lpt8"
            | "lpt9"
    )
}

#[cfg(test)]
mod tests {
    use super::{MAX_EXTENSION_ID_LEN, is_valid_extension_id};

    #[test]
    fn enforces_max_extension_id_length() {
        let prefix = "nanika.";
        let at_limit = format!(
            "{prefix}{}",
            "a".repeat(MAX_EXTENSION_ID_LEN - prefix.len())
        );
        let over_limit = format!("{at_limit}a");

        assert_eq!(at_limit.len(), MAX_EXTENSION_ID_LEN);
        assert!(is_valid_extension_id(&at_limit));
        assert_eq!(over_limit.len(), MAX_EXTENSION_ID_LEN + 1);
        assert!(!is_valid_extension_id(&over_limit));
    }
}
