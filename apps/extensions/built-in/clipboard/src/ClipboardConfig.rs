use nanika_protocol::{ExtensionConfiguration, IntegerLimit};

const MAX_ENTRIES_KEY: &str = "clipboard.maxEntries";
const MAX_AGE_DAYS_KEY: &str = "clipboard.maxAgeDays";
const MAX_MAX_ENTRIES: u32 = 5_000;
const MAX_MAX_AGE_DAYS: u32 = 3_650;
const MILLIS_PER_DAY: u64 = 24 * 60 * 60 * 1_000;

/// Clipboard history retention policy supplied by the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardConfig {
    pub syntax_highlighting: bool,
    pub max_entries: Option<u32>,
    pub max_age_days: Option<u32>
}

impl ClipboardConfig {
    pub fn from_configuration(configuration: &ExtensionConfiguration) -> Self {
        let values = configuration.values();
        Self {
            syntax_highlighting: values
                .get("clipboard.syntaxHighlighting")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(true),
            max_entries: _integer_limit(values.get(MAX_ENTRIES_KEY), MAX_MAX_ENTRIES, 50),
            max_age_days: _integer_limit(values.get(MAX_AGE_DAYS_KEY), MAX_MAX_AGE_DAYS, 7)
        }
    }

    pub fn cutoff_millis(&self, now: u64) -> Option<u64> {
        self.max_age_days
            .map(|days| now.saturating_sub(u64::from(days).saturating_mul(MILLIS_PER_DAY)))
    }
}

fn _integer_limit(value: Option<&serde_json::Value>, maximum: u32, default: u32) -> Option<u32> {
    let Some(limit) =
        value.and_then(|value| serde_json::from_value::<IntegerLimit>(value.clone()).ok())
    else {
        return Some(default);
    };
    // A malformed remembered limit must never opt the user into unlimited retention.
    let Ok(value) = u32::try_from(limit.value) else {
        return Some(default);
    };
    if !(1..=maximum).contains(&value) {
        return Some(default);
    }
    limit.effective().map(|_| value)
}
