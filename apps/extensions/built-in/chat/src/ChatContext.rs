use nanika_extension_chat::sanitize_metadata;
use nanika_protocol::{LocalizedText, ViewMetadata, message};

#[derive(Clone, Default)]
pub(crate) struct ChatContext {
    pub directory: Option<std::path::PathBuf>,
    pub account: Option<Result<nanika_extension_chat::ProviderAccount, String>>,
    pub policy: Vec<ViewMetadata>,
    _model: Option<String>
}

impl ChatContext {
    pub(crate) fn summary(&self, provider: nanika_extension_chat::Provider) -> Vec<ViewMetadata> {
        let mut entries = self.metadata(provider);
        entries.truncate(2);
        if let Some(model) = &self._model {
            let sanitized = sanitize_metadata(model, 512);
            if let Some(entry) = entries.get_mut(1) {
                entry.value = if sanitized.is_empty() {
                    message("context-unknown", []).into()
                } else {
                    sanitized.into()
                };
            }
        } else {
            entries.pop();
        }
        if self.directory.is_none() {
            entries.remove(0);
        }
        if let Some(directory) = &self.directory {
            let home = directories::UserDirs::new();
            let display = home
                .as_ref()
                .and_then(|home| directory.strip_prefix(home.home_dir()).ok())
                .map(|relative| format!("~/{}", relative.display()))
                .unwrap_or_else(|| directory.to_string_lossy().into_owned());
            let sanitized = sanitize_metadata(&display, 512);
            if !sanitized.is_empty() {
                entries[0].value = sanitized.into();
            }
        }
        entries
    }

    pub(crate) fn set_model_summary(&mut self, summary: Option<String>) {
        self._model = summary
            .map(|value| sanitize_metadata(&value, 2_048))
            .filter(|value| !value.is_empty());
    }

    pub(crate) fn metadata(&self, provider: nanika_extension_chat::Provider) -> Vec<ViewMetadata> {
        let unknown = || message("context-unknown", []);
        let directory: LocalizedText = self
            .directory
            .as_ref()
            .and_then(|path| path.to_str())
            .map(|value| sanitize_metadata(value, 2_048))
            .filter(|value| !value.is_empty())
            .map(Into::into)
            .unwrap_or_else(unknown);
        let model: LocalizedText = self
            ._model
            .as_deref()
            .map(|value| sanitize_metadata(value, 2_048))
            .filter(|value| !value.is_empty())
            .map(Into::into)
            .unwrap_or_else(unknown);
        let account = match &self.account {
            None => message("context-loading", []),
            Some(Ok(nanika_extension_chat::ProviderAccount::Known(account))) => {
                Some(sanitize_metadata(account, 2_048))
                    .filter(|value| !value.is_empty())
                    .map(Into::into)
                    .unwrap_or_else(unknown)
            }
            Some(Ok(nanika_extension_chat::ProviderAccount::SignInRequired)) => {
                provider.adapter().sign_in_hint()
            }
            Some(Ok(nanika_extension_chat::ProviderAccount::Unknown)) => unknown(),
            Some(Err(error)) => Some(sanitize_metadata(error, 2_048))
                .filter(|value| !value.is_empty())
                .map(Into::into)
                .unwrap_or_else(unknown)
        };
        let mut metadata: Vec<_> = [
            ("context-directory", directory),
            ("context-model", model),
            ("context-account", account)
        ]
        .into_iter()
        .map(|(title, value)| ViewMetadata {
            copyable: (title == "context-directory" && self.directory.is_some()).then_some(true),
            tone: None,
            title: message(title, []),
            value: value.into()
        })
        .collect();
        metadata.extend(self.policy.iter().cloned());
        metadata
    }
}
