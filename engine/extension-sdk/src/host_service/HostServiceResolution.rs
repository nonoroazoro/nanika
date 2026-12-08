use crate::HostServiceMatch;

/// Outcome of correlating an incoming `Message::HostResponse` against pending requests.
#[derive(Debug, Clone, PartialEq)]
pub enum HostServiceResolution<T> {
    Unknown,
    Matched(HostServiceMatch<T>),
    Mismatched
}
