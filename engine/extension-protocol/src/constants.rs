pub const PROTOCOL_NAME: &str = "nanika.extension.v1";

/// Bound transport allocation before decoding or applying message-specific budgets.
pub const MAX_EXTENSION_MESSAGE_BYTES: usize = 64 * 1024 * 1024;

/// Host-defined activation action for a static command contribution.
pub const COMMAND_EXECUTE_ACTION_ID: &str = "command.execute";

/// Host-defined activation action for a static view contribution.
pub const VIEW_OPEN_ACTION_ID: &str = "view.open";

/// Unicode scalar values requested per progressive plain-text batch.
pub const DETAIL_TEXT_BATCH_CHARS: usize = 16_384;

/// Resident plain-text preview budget, including chunks without visible glyphs.
/// Full payload storage and copy actions remain the extension's responsibility.
// Keep metadata arithmetic exactly representable across Rust and JavaScript. This is
// an addressability boundary, not a per-conversation retention or transmission budget.
pub const MAX_DETAIL_TEXT_CHUNKS: usize = (1usize << 48) / (DETAIL_TEXT_BATCH_CHARS * 2);

/// Maximum UTF-16 code units permitted for an inline conversation attachment payload (1 MiB delivery lane).
pub const MAX_CONVERSATION_ATTACHMENT_CHARS: usize = 1_048_576;

/// A delivery bound, never a limit on searchable or retained items.
pub const MAX_VIEW_ITEMS: usize = 500;

/// Shared Fluent input bounds, enforced before consulting resource contracts.
pub const MAX_MESSAGE_ID_BYTES: usize = 128;
pub const MAX_MESSAGE_ARGUMENTS: usize = 16;
pub const MAX_MESSAGE_ARGUMENT_BYTES: usize = 2_048;
pub const MAX_MESSAGE_INTEGER: i64 = 9_007_199_254_740_991;

/// Error presentation and raw diagnostics have separate admission budgets.
pub const MAX_ERROR_MESSAGE_CHARS: usize = 2_048;
pub const MAX_ERROR_DETAIL_BYTES: usize = 16 * 1_024;
