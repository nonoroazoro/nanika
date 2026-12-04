use super::_worker_error;

#[test]
fn provider_failures_always_produce_a_terminal_result() {
    assert!(_worker_error(|| Ok(())).is_none());
    assert_eq!(
        _worker_error(|| Err(std::io::Error::other("transport failed").into())).as_deref(),
        Some("transport failed")
    );
    assert_eq!(
        _worker_error(|| panic!("malformed provider response")).as_deref(),
        Some("Agent worker failed unexpectedly: malformed provider response")
    );
}
