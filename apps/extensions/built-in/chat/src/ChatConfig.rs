use std::path::PathBuf;

use nanika_protocol::ExtensionConfiguration;

use crate::{Provider, ProviderSettings};

/// Complete validated preferences. Build a replacement before changing the live snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatConfig {
    pub directory: Option<PathBuf>,
    pub proxy: Option<String>,
    pub providers: Vec<ProviderSettings>
}

impl ChatConfig {
    pub fn from_configuration(configuration: &ExtensionConfiguration) -> Result<Self, String> {
        if configuration.values().len() != Provider::ALL.len() * 3 + 2 {
            return Err(
                "Chat configuration must contain exactly the declared provider preferences.".into()
            );
        }
        let providers = Provider::ALL
            .into_iter()
            .map(|provider| {
                let prefix = format!("chat.{}", provider.id());
                let enabled = configuration
                    .values()
                    .get(&format!("{prefix}.enabled"))
                    .and_then(serde_json::Value::as_bool)
                    .ok_or("Provider enablement must be a boolean.")?;
                let path = configuration
                    .values()
                    .get(&format!("{prefix}.executable"))
                    .and_then(serde_json::Value::as_str)
                    .ok_or("Executable override must be a string.")?;
                let executable = _executable(path)?;
                let proxy_raw = configuration
                    .values()
                    .get(&format!("{prefix}.proxy"))
                    .and_then(serde_json::Value::as_str)
                    .ok_or("Proxy address must be a string.")?;
                let proxy = _proxy(proxy_raw)?;
                Ok(ProviderSettings {
                    provider,
                    enabled,
                    executable,
                    proxy
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let directories = configuration
            .values()
            .get("chat.directory")
            .and_then(serde_json::Value::as_array)
            .filter(|values| values.len() <= 1)
            .ok_or("Choose at most one conversation directory.")?;
        let proxy_raw = configuration
            .values()
            .get("chat.proxy")
            .and_then(serde_json::Value::as_str)
            .ok_or("Proxy address must be a string.")?;
        let proxy = _proxy(proxy_raw)?;
        let directory = directories
            .first()
            .map(|value| {
                let value = value
                    .as_str()
                    .ok_or("Conversation directory must be a path.")?;
                _executable(value)?
                    .ok_or_else(|| "Conversation directory must not be empty.".to_owned())
            })
            .transpose()?;
        Ok(Self {
            directory,
            proxy,
            providers
        })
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

fn _executable(value: &str) -> Result<Option<PathBuf>, String> {
    if value.is_empty() {
        return Ok(None);
    }
    let path = PathBuf::from(value);
    if value.len() > 4_096
        || value.contains('\0')
        || value.chars().any(char::is_control)
        || !path.is_absolute()
    {
        return Err("Executable override must be an absolute path of at most 4,096 bytes.".into());
    }
    // An unavailable absolute override remains user intent. Discovery must report its failure
    // rather than substituting another installation or deleting this preference.
    Ok(Some(path))
}

fn _proxy(value: &str) -> Result<Option<String>, String> {
    Ok(crate::proxy_probe::validate_proxy_url(value)?.map(|parsed| parsed.normalized))
}
