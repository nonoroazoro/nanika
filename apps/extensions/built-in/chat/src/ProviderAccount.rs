/// Public account state from the installed CLI. Never contains authentication material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderAccount {
    Known(String),
    SignInRequired,
    Unknown
}
