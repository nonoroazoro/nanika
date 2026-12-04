use nanika_extension_chat::ProviderSelect;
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
        if self._model.is_none() {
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
            entries[0].value = display.chars().take(512).collect::<String>().into();
        }
        entries
    }

    pub(crate) fn set_model(&mut self, options: Option<&ProviderSelect>) {
        self._model = options.and_then(|select| {
            select
                .options
                .iter()
                .find(|entry| entry.value == select.current_value)
                .map(|entry| entry.name.clone())
                .filter(|name| {
                    !name.trim().is_empty()
                        && name.chars().count() <= 256
                        && !name.chars().any(char::is_control)
                })
        });
    }

    pub(crate) fn metadata(&self, provider: nanika_extension_chat::Provider) -> Vec<ViewMetadata> {
        let unknown = || message("context-unknown", []);
        let directory: LocalizedText = self
            .directory
            .as_ref()
            .and_then(|path| path.to_str())
            .map(|value| value.to_owned().into())
            .unwrap_or_else(unknown);
        let model: LocalizedText = self
            ._model
            .as_ref()
            .map(|value| value.clone().into())
            .unwrap_or_else(unknown);
        let account = match &self.account {
            None => message("context-loading", []),
            Some(Ok(nanika_extension_chat::ProviderAccount::Known(account))) => {
                account.clone().into()
            }
            Some(Ok(nanika_extension_chat::ProviderAccount::SignInRequired)) => provider
                .adapter()
                .map(|adapter| adapter.sign_in_hint())
                .unwrap_or_else(|_| message("context-sign-in-required", [])),
            Some(Ok(nanika_extension_chat::ProviderAccount::Unknown)) => unknown(),
            Some(Err(error)) => error.chars().take(512).collect::<String>().into()
        };
        let mut metadata: Vec<_> = [
            ("context-directory", directory),
            ("context-model", model),
            ("context-account", account)
        ]
        .into_iter()
        .map(|(title, value)| ViewMetadata {
            copyable: (title == "context-directory" && self.directory.is_some()).then_some(true),
            title: message(title, []),
            value: value.into()
        })
        .collect();
        metadata.extend(self.policy.iter().cloned());
        metadata
    }
}
