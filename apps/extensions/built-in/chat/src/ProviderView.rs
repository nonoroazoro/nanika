use nanika_extension_chat::{Provider, ProviderDetection, ProviderInstallation};
use nanika_protocol::{
    ListItem, ListLayout, ListSection, ListSelection, ListView, LocalizedText, View, message
};

/// Transient provider overview. No transcript, native title or installation database is stored.
#[derive(Default)]
pub(crate) struct ProviderView {
    pub installations: Vec<ProviderInstallation>,
    pub scanning: bool,
    pub failure: bool,
    pub query: String,
    pub selected: Option<String>,
    pub revision: u64,
    pub collection: u64,
    pub open: bool,
    pub session_provider: Option<Provider>,
    pub session_context: Vec<nanika_protocol::ViewMetadata>
}

#[cfg(test)]
#[path = "../tests/ProviderView.rs"]
mod tests;

impl ProviderView {
    pub(crate) fn publication(&self) -> View {
        let detected = self.installations.iter().any(|installation| {
            matches!(installation.detection, ProviderDetection::Detected { .. })
        });
        let items: Vec<_> = Provider::ALL
            .into_iter()
            .filter(|provider| {
                self.installations.iter().any(|installation| {
                    installation.provider == *provider
                        && matches!(installation.detection, ProviderDetection::Detected { .. })
                }) && provider
                    .name()
                    .to_lowercase()
                    .contains(&self.query.to_lowercase())
            })
            .map(|provider| ListItem {
                id: provider.id().into(),
                title: provider.name().into(),
                subtitle: self.installations.iter().find_map(|installation| {
                    if installation.provider != provider {
                        return None;
                    }
                    match &installation.detection {
                        ProviderDetection::Detected { version, .. } => Some(version.clone().into()),
                        _ => None
                    }
                }),
                icon: Some(nanika_protocol::ViewItemIcon::Package {
                    path: format!("assets/providers/{}.png", provider.id())
                }),
                actions: if provider.adapter().is_ok() {
                    vec![nanika_protocol::Action::primary(
                        "chat",
                        message("action-open-conversation", [])
                    )]
                } else {
                    Vec::new()
                }
            })
            .collect();
        let selection = self
            .selected
            .as_ref()
            .and_then(|id| items.iter().position(|item| &item.id == id))
            .or_else(|| (!items.is_empty()).then_some(0))
            .map(|index| ListSelection {
                index,
                item: items[index].clone()
            });
        let detail = selection.as_ref().and_then(|selection| {
            Provider::ALL
                .into_iter()
                .find(|provider| provider.id() == selection.item.id)
                .map(|provider| self._detail(provider))
        });
        View::List {
            list: Box::new(ListView {
                title: message("extension-name", []),
                search_placeholder: message("provider-search", []),
                search_text: self.query.clone(),
                empty_title: message(
                    if detected {
                        "provider-empty"
                    } else {
                        "provider-none"
                    },
                    []
                ),
                empty_description: message(
                    if detected {
                        "provider-empty-description"
                    } else {
                        "provider-none-description"
                    },
                    []
                ),
                has_more: false,
                empty_loading: self.scanning.then(|| message("provider-scanning", [])),
                empty_configuration: (!detected && !self.scanning).then(|| {
                    nanika_protocol::ViewConfigurationControl {
                        title: message("action-open-settings", []),
                        directory_key: None
                    }
                }),
                layout: if items.is_empty() {
                    ListLayout::Plain
                } else {
                    ListLayout::Split
                },
                collection_id: format!("providers-{}", self.collection),
                selection,
                detail,
                filter: None,
                sections: vec![ListSection {
                    id: "providers".into(),
                    title: None,
                    offset: 0,
                    total: items.len(),
                    items
                }]
            })
        }
    }

    pub(crate) fn read(
        &self,
        read: &nanika_protocol::TextRead
    ) -> Option<nanika_protocol::TextChunk> {
        let View::List { list } = self.publication() else {
            return None;
        };
        let detail = list.detail?;
        let nanika_protocol::DetailContent::Text {
            value, document, ..
        } = detail.content
        else {
            return None;
        };
        nanika_protocol::TextDocumentIndex::new(document.id, document.revision, &value)
            .ok()?
            .read(&value, read)
            .ok()
    }

    fn _detail(&self, provider: Provider) -> nanika_protocol::DetailView {
        use nanika_protocol::{DetailContent, DetailView, TextDocumentIndex, ViewMetadata};
        let installation = self
            .installations
            .iter()
            .find(|item| item.provider == provider);
        let unknown = || message("context-unknown", []);
        let path = installation
            .and_then(|item| item.executable.as_ref())
            .and_then(|executable| executable.candidate.launch_path.to_str())
            .filter(|path| path.len() <= 4096)
            .map(|path| path.to_owned().into())
            .unwrap_or_else(unknown);
        let version = installation
            .and_then(|item| match &item.detection {
                ProviderDetection::Detected { version } => Some(version.clone().into()),
                _ => None
            })
            .unwrap_or_else(unknown);
        let mut metadata = vec![
            ViewMetadata {
                copyable: None,
                title: message("provider-command", []),
                value: path.into()
            },
            ViewMetadata {
                copyable: None,
                title: message("provider-version", []),
                value: version.into()
            },
            ViewMetadata {
                copyable: None,
                title: message("provider-status", []),
                value: self._status(provider).into()
            },
        ];
        if self.session_provider == Some(provider) {
            metadata.extend(self.session_context.clone());
        }
        let value = provider.name().to_owned();
        let document = TextDocumentIndex::new(
            format!("provider-{}", provider.id()),
            self.revision.max(1).to_string(),
            &value
        )
        .expect("fixed provider label fits the text contract")
        .document;
        DetailView {
            title: None,
            content: DetailContent::Text {
                value,
                document,
                syntax_highlighting: false
            },
            metadata,
            actions: vec![]
        }
    }

    fn _status(&self, provider: Provider) -> LocalizedText {
        let Some(installation) = self
            .installations
            .iter()
            .find(|item| item.provider == provider)
        else {
            return message("provider-not-checked", []);
        };
        let reference = match &installation.detection {
            ProviderDetection::Disabled => "provider-disabled",
            ProviderDetection::NotInstalled => "provider-not-installed",
            ProviderDetection::InvalidOverride(_) => "provider-invalid-override",
            ProviderDetection::Failed(_) => "provider-discovery-failed",
            ProviderDetection::TimedOut => "provider-timeout",
            ProviderDetection::WrongExecutable => "provider-wrong-executable",
            ProviderDetection::InvalidVersion => "provider-invalid-version",
            ProviderDetection::Detected { version } => {
                return message(
                    if provider.adapter().is_ok() {
                        "provider-codex-detected"
                    } else {
                        "provider-detected"
                    },
                    [("version".into(), version.clone().into())]
                );
            }
        };
        message(reference, [])
    }
}
