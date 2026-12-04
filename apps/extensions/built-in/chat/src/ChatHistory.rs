use nanika_extension_chat::ProviderHistoryEntry;
use nanika_protocol::{
    Action, ListItem, ListLayout, ListSection, ListSelection, ListView, View, message
};

/// A bounded native result prefix. Search and cursors are owned by the CLI, never a local index.
#[derive(Default)]
pub(crate) struct ChatHistory {
    pub loaded: bool,
    pub entries: Vec<ProviderHistoryEntry>,
    pub cursor: Option<String>,
    pub requested_cursor: Option<String>,
    pub loading: bool,
    pub searching: bool,
    pub error: Option<String>,
    pub query: String,
    pub requested_query: String,
    pub offset: usize,
    pub count: usize,
    pub cursors: std::collections::HashSet<String>,
    pub selected: usize,
    pub collection: u64,
    pub unfiltered: Option<Vec<ProviderHistoryEntry>>
}

impl ChatHistory {
    /// Restore only provider-returned inventory, never infer the full list from search results.
    pub(crate) fn restore_inventory(&mut self) -> bool {
        let Some(entries) = &self.unfiltered else {
            return false;
        };
        self.entries.clone_from(entries);
        self.loaded = true;
        self.error = None;
        self.cursor = None;
        self.cursors.clear();
        self.collection += 1;
        true
    }

    pub(crate) fn publication(&self, provider: nanika_extension_chat::Provider) -> View {
        let mut items = Vec::new();
        let query = self.query.trim().to_lowercase();
        let fallback_title = provider.name();
        items.extend(
            self.entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| {
                    (!self.loading && self.requested_query == self.query)
                        || query.is_empty()
                        || entry
                            .title
                            .as_deref()
                            .unwrap_or(fallback_title)
                            .to_lowercase()
                            .contains(&query)
                })
                .map(|(index, entry)| {
                    let mut action = Action::primary("load", message("history-load", []));
                    action.enabled = true;
                    ListItem {
                        id: format!("session-{}-{index}", self.collection),
                        title: entry
                            .title
                            .as_deref()
                            .unwrap_or(fallback_title)
                            .chars()
                            .filter(|c| !c.is_control())
                            .take(256)
                            .collect::<String>()
                            .into(),
                        subtitle: Some(
                            entry
                                .cwd
                                .to_string_lossy()
                                .chars()
                                .filter(|c| !c.is_control())
                                .take(512)
                                .collect::<String>()
                                .into()
                        ),
                        icon: Some(nanika_protocol::ViewItemIcon::Chat),
                        actions: vec![action]
                    }
                })
        );
        if let Some(error) = &self.error {
            let mut retry = Action::primary("retry-history", message("history-retry", []));
            retry.icon = Some(nanika_protocol::ActionIcon::RotateCw);
            retry.enabled = !self.loading;
            items.push(ListItem {
                id: "history-error".into(),
                title: message("history-read-failed", []),
                subtitle: Some(error.clone().into()),
                icon: Some(nanika_protocol::ViewItemIcon::Text),
                actions: vec![retry]
            });
        }
        let selection = (!items.is_empty()).then(|| {
            let index = self.selected.min(items.len() - 1);
            ListSelection {
                index,
                item: items[index].clone()
            }
        });
        let total = items.len();
        let offset = self.offset.min(total.saturating_sub(1));
        let items = items
            .into_iter()
            .skip(offset)
            .take(self.count.clamp(50, 500))
            .collect();
        View::List {
            list: Box::new(ListView {
                title: message("history-title", []),
                search_placeholder: message("history-search", []),
                search_text: self.query.clone(),
                empty_title: message("history-title", []),
                empty_description: self.error.clone().map(Into::into).unwrap_or_else(|| {
                    message(
                        if self.query.trim().is_empty() {
                            "history-empty"
                        } else {
                            "history-no-matches"
                        },
                        []
                    )
                }),
                has_more: self.cursor.is_some() && !self.loading && self.error.is_none(),
                empty_loading: (self.loading
                    && (self.searching
                        || !self.loaded
                        || (self.requested_cursor.is_some()
                            && self.requested_query == self.query)))
                    .then(|| {
                        message(
                            if self.query.trim().is_empty() {
                                "history-loading"
                            } else {
                                "history-searching"
                            },
                            []
                        )
                    }),
                empty_configuration: None,
                layout: ListLayout::Plain,
                collection_id: format!("history-{}", self.collection),
                selection,
                detail: None,
                filter: None,
                sections: vec![ListSection {
                    id: "history".into(),
                    title: None,
                    offset,
                    total,
                    items
                }]
            })
        }
    }
}
