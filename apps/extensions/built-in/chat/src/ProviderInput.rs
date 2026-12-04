/// Provider syntax translated into semantic conversation input, never another provider's syntax.
#[derive(Debug, PartialEq, Eq)]
pub enum ProviderInput {
    Prompt(crate::ProviderPrompt),
    Rename(String),
    New,
    History,
    Permissions
}
