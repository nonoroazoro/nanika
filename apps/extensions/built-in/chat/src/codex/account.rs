use crate::ProviderAccount;
use serde_json::Value;
use std::io;

/// Read public App Server account fields. Missing authentication evidence stays unknown.
pub(super) fn account_info(response: &Value) -> io::Result<ProviderAccount> {
    let Some(account) = response.get("account").filter(|value| !value.is_null()) else {
        return Ok(
            if response.get("requiresOpenaiAuth").and_then(Value::as_bool) == Some(true) {
                ProviderAccount::SignInRequired
            } else {
                ProviderAccount::Unknown
            }
        );
    };
    let label = match account.get("type").and_then(Value::as_str) {
        Some("apiKey") => "API key".to_owned(),
        Some("amazonBedrock") => "Amazon Bedrock".to_owned(),
        Some("gcp") => "Google Cloud".to_owned(),
        Some("chatgpt") => {
            let email = account
                .get("email")
                .and_then(Value::as_str)
                .unwrap_or("ChatGPT");
            let plan = account
                .get("planType")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            format!("{email} ({plan})")
        }
        _ => return Ok(ProviderAccount::Unknown)
    };
    if label.chars().count() > 256 || label.chars().any(char::is_control) {
        return Err(io::Error::other("Invalid public account information."));
    }
    Ok(ProviderAccount::Known(label))
}

#[cfg(test)]
#[path = "../../tests/codex/account.rs"]
mod tests;
