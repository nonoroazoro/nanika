/// A detected executable still needs native initialization, authentication and capability negotiation.
#[derive(Debug, PartialEq, Eq)]
pub enum ProviderDetection {
    Disabled,
    NotInstalled,
    InvalidOverride(String),
    Failed(String),
    TimedOut,
    WrongExecutable,
    InvalidVersion,
    Detected { version: String }
}
