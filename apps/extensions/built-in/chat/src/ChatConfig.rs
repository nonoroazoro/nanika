use std::path::PathBuf;

use nanika_protocol::ExtensionConfiguration;

use crate::{Provider, ProviderSettings};

/// Complete validated preferences. Build a replacement before changing the live snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatConfig {
    pub directory: Option<PathBuf>,
    pub proxy: Option<String>,
    /// Only Test Proxy needs to distinguish an invalid override from a blank one.
    /// None denotes the global field. Never retain failed URLs or their credentials.
    pub invalid_proxies: Vec<Option<Provider>>,
    pub providers: Vec<ProviderSettings>
}

impl ChatConfig {
    /// Optional overrides are independent. Never pass malformed values to a child process.
    pub fn from_configuration(configuration: &ExtensionConfiguration) -> Self {
        let values = configuration.values();
        let mut invalid_proxies = Vec::new();
        let mut proxy = |key: &str, provider: Option<Provider>| {
            let raw = values.get(key)?.as_str()?;
            match crate::proxy_probe::validate_proxy_url(raw) {
                Ok(parsed) => parsed.map(|proxy| proxy.normalized),
                Err(_) => {
                    invalid_proxies.push(provider);
                    None
                }
            }
        };
        let providers = Provider::ALL
            .into_iter()
            .map(|provider| {
                let prefix = format!("chat.{}", provider.id());
                ProviderSettings {
                    provider,
                    enabled: values
                        .get(&format!("{prefix}.enabled"))
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(true),
                    executable: values
                        .get(&format!("{prefix}.executable"))
                        .and_then(serde_json::Value::as_str)
                        .and_then(_absolute_path),
                    proxy: proxy(&format!("{prefix}.proxy"), Some(provider))
                }
            })
            .collect();
        let directory = values
            .get("chat.directory")
            .and_then(serde_json::Value::as_array)
            .filter(|paths| paths.len() == 1)
            .and_then(|paths| paths[0].as_str())
            .and_then(_absolute_path);
        Self {
            directory,
            proxy: proxy("chat.proxy", None),
            invalid_proxies,
            providers
        }
    }

    /// Returns explicit settings declared for `provider`, without applying global fallbacks.
    pub fn provider(&self, provider: Provider) -> Option<&ProviderSettings> {
        self.providers.iter().find(|item| item.provider == provider)
    }

    /// Returns the effective proxy for `provider`, giving agent-specific overrides priority over `chat.proxy`.
    pub fn effective_proxy(&self, provider: Provider) -> Option<&str> {
        self.providers
            .iter()
            .find(|item| item.provider == provider)
            .and_then(|item| item.proxy.as_deref())
            .or(self.proxy.as_deref())
    }

    /// Returns resolved provider settings with `chat.proxy` fallback when the provider is enabled.
    pub fn resolved_provider_settings(&self, provider: Provider) -> Option<ProviderSettings> {
        let mut settings = self
            .providers
            .iter()
            .find(|item| item.provider == provider && item.enabled)?
            .clone();
        settings.proxy = self.effective_proxy(provider).map(str::to_owned);
        Some(settings)
    }
}

fn _absolute_path(value: &str) -> Option<PathBuf> {
    // Keep unavailable absolute overrides so discovery never substitutes another installation.
    (value.len() <= 4096
        && !value.chars().any(char::is_control)
        && std::path::Path::new(value).is_absolute())
    .then(|| PathBuf::from(value))
}
