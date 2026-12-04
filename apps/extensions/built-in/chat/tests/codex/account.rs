use super::*;
use serde_json::json;

#[test]
fn account_status_distinguishes_confirmed_sign_in_from_unknown_authentication() {
    for (value, expected) in [
        (
            json!({"account": null, "requiresOpenaiAuth": true}),
            ProviderAccount::SignInRequired
        ),
        (
            json!({"account": null, "requiresOpenaiAuth": false}),
            ProviderAccount::Unknown
        ),
        (json!({}), ProviderAccount::Unknown),
        (
            json!({"account": {"type": "future"}, "requiresOpenaiAuth": true}),
            ProviderAccount::Unknown
        ),
        (
            json!({"account": {"type": "apiKey"}}),
            ProviderAccount::Known("API key".into())
        )
    ] {
        assert_eq!(account_info(&value).unwrap(), expected);
    }
    assert!(
        account_info(&json!({"account": {"type": "chatgpt", "email": "bad\u{0000}label"}}))
            .is_err()
    );
}
