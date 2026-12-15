use nanika_extension_chat::{Provider, ProviderDetection, ProviderInstallation, sanitize_metadata};
use nanika_protocol::{
    ListItem, ListLayout, ListSection, ListSelection, ListView, LocalizedText, View, ViewMetadata,
    ViewMetadataTone, message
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
    pub session_context: Vec<ViewMetadata>
}

#[cfg(test)]
#[path = "../tests/ProviderView.rs"]
mod tests;

impl ProviderView {
    pub(crate) fn publication(&self) -> View {
        let query = self.query.to_lowercase();
        let has_installations = !self.installations.is_empty();
        let mut entries: Vec<_> = Provider::ALL
            .into_iter()
            .filter_map(|provider| {
                let installation = self
                    .installations
                    .iter()
                    .find(|item| item.provider == provider)?;
                provider
                    .name()
                    .to_lowercase()
                    .contains(&query)
                    .then_some((provider, installation))
            })
            .collect();
        entries.sort_by_key(|(_, installation)| _tier(&installation.detection));
        let items: Vec<_> = entries
            .into_iter()
            .map(|(provider, installation)| _item(provider, installation))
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
                    if has_installations {
                        "provider-empty"
                    } else if self.failure {
                        "provider-discovery-failed"
                    } else {
                        "provider-none"
                    },
                    []
                ),
                empty_description: message(
                    if has_installations {
                        "provider-empty-description"
                    } else {
                        "provider-none-description"
                    },
                    []
                ),
                has_more: false,
                empty_loading: self.scanning.then(|| message("provider-scanning", [])),
                empty_configuration: (!has_installations && !self.scanning).then(|| {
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
        use nanika_protocol::{DetailContent, DetailView, TextDocumentIndex};
        let installation = self
            .installations
            .iter()
            .find(|item| item.provider == provider);
        let command_path = installation.and_then(|item| {
            item.executable
                .as_ref()
                .and_then(|executable| executable.candidate.launch_path.to_str())
                .or_else(|| {
                    item.configured_path
                        .as_deref()
                        .and_then(|path| path.to_str())
                })
                .filter(|path| path.len() <= 4096)
        });
        let mut metadata = Vec::new();
        match installation.map(|item| &item.detection) {
            Some(ProviderDetection::Detected { version }) => {
                if let Some(path) = command_path {
                    metadata.push(ViewMetadata {
                        copyable: None,
                        tone: None,
                        title: message("provider-command", []),
                        value: sanitize_metadata(path, 2_048).into()
                    });
                }
                metadata.push(ViewMetadata {
                    copyable: None,
                    tone: None,
                    title: message("provider-version", []),
                    value: sanitize_metadata(version, 2_048).into()
                });
                metadata.push(ViewMetadata {
                    copyable: None,
                    tone: Some(ViewMetadataTone::Positive),
                    title: message("provider-status", []),
                    value: self._status(provider).into()
                });
                if self.session_provider == Some(provider) {
                    metadata.extend(self.session_context.clone());
                }
            }
            Some(
                detection @ (ProviderDetection::InvalidOverride(_)
                | ProviderDetection::WrongExecutable
                | ProviderDetection::InvalidVersion
                | ProviderDetection::TimedOut
                | ProviderDetection::Failed(_))
            ) => {
                if let Some(path) = command_path {
                    metadata.push(ViewMetadata {
                        copyable: None,
                        tone: None,
                        title: message("provider-command", []),
                        value: sanitize_metadata(path, 2_048).into()
                    });
                }
                let tone = if matches!(detection, ProviderDetection::TimedOut) {
                    ViewMetadataTone::Warning
                } else {
                    ViewMetadataTone::Danger
                };
                metadata.push(ViewMetadata {
                    copyable: None,
                    tone: Some(tone),
                    title: message("provider-status", []),
                    value: self._status(provider).into()
                });
            }
            Some(ProviderDetection::NotInstalled | ProviderDetection::Disabled) | None => {
                metadata.push(ViewMetadata {
                    copyable: None,
                    tone: Some(ViewMetadataTone::Muted),
                    title: message("provider-status", []),
                    value: self._status(provider).into()
                });
            }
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
            ProviderDetection::Detected { .. } => "provider-ready"
        };
        message(reference, [])
    }
}

fn _tier(detection: &ProviderDetection) -> u8 {
    match detection {
        ProviderDetection::Detected { .. } => 0,
        ProviderDetection::InvalidOverride(_)
        | ProviderDetection::WrongExecutable
        | ProviderDetection::InvalidVersion
        | ProviderDetection::TimedOut
        | ProviderDetection::Failed(_) => 1,
        ProviderDetection::NotInstalled | ProviderDetection::Disabled => 2
    }
}

fn _item(provider: Provider, installation: &ProviderInstallation) -> ListItem {
    let (subtitle, muted, actions) = match &installation.detection {
        ProviderDetection::Detected { version } => (
            Some(sanitize_metadata(version, 512).into()),
            false,
            vec![nanika_protocol::Action::primary(
                "chat",
                message("action-open-conversation", [])
            )]
        ),
        ProviderDetection::InvalidOverride(_) => (
            Some(message("provider-subtitle-invalid-override", [])),
            false,
            Vec::new()
        ),
        ProviderDetection::WrongExecutable => (
            Some(message("provider-subtitle-wrong-executable", [])),
            false,
            Vec::new()
        ),
        ProviderDetection::InvalidVersion => (
            Some(message("provider-subtitle-invalid-version", [])),
            false,
            Vec::new()
        ),
        ProviderDetection::TimedOut => (
            Some(message("provider-subtitle-timeout", [])),
            false,
            Vec::new()
        ),
        ProviderDetection::Failed(_) => (
            Some(message("provider-subtitle-failed", [])),
            false,
            Vec::new()
        ),
        ProviderDetection::NotInstalled => (
            Some(message("provider-subtitle-not-installed", [])),
            true,
            Vec::new()
        ),
        ProviderDetection::Disabled => (
            Some(message("provider-subtitle-disabled", [])),
            true,
            Vec::new()
        )
    };
    ListItem {
        id: provider.id().into(),
        title: provider.name().into(),
        subtitle,
        icon: Some(nanika_protocol::ViewItemIcon::Package {
            path: format!("assets/providers/{}.png", provider.id())
        }),
        muted,
        actions
    }
}
