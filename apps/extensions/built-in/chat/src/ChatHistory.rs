use std::path::PathBuf;

use nanika_extension_chat::{Provider, ProviderHistoryEntry, ProviderHistoryPage};
use nanika_protocol::{
    Action, ListItem, ListLayout, ListSection, ListSelection, ListView, View, ViewEvent, message
};

/// Action returned from handling a history child-view interaction or background reply.
pub(crate) enum HistoryAction {
    None,
    Request {
        query: String,
        cursor: Option<String>
    },
    Load {
        session: String,
        directory: PathBuf,
        title: String
    }
}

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
    /// Begins or queues a history page request unless one is already in flight.
    pub(crate) fn start_request(&mut self, cursor: Option<String>) -> HistoryAction {
        if self.loading {
            return HistoryAction::None;
        }
        self.requested_query = self.query.clone();
        self.requested_cursor = cursor.clone();
        if self.error.take().is_some() {
            self.collection += 1;
        }
        self.loading = true;
        HistoryAction::Request {
            query: self.query.clone(),
            cursor
        }
    }

    /// Requests an unfiltered page without disturbing any preserved History search filter.
    pub(crate) fn start_unfiltered_request(&mut self) -> HistoryAction {
        if self.loading {
            return HistoryAction::None;
        }
        self.requested_query.clear();
        self.requested_cursor = None;
        if self.error.take().is_some() {
            self.collection += 1;
        }
        self.loading = true;
        HistoryAction::Request {
            query: String::new(),
            cursor: None
        }
    }

    /// Processes a provider history page response and returns a follow-up request if search text
    /// changed while the previous query was in flight.
    pub(crate) fn apply_page(
        &mut self,
        result: std::io::Result<Box<ProviderHistoryPage>>,
        history_open: bool
    ) -> HistoryAction {
        self.loading = false;
        if let Ok(page) = &result
            && self.requested_query != self.query
            && self.requested_query.trim().is_empty()
            && self.requested_cursor.is_none()
            && page.sessions.len() <= 256
        {
            // Preserve background unfiltered inventory even if the user started filtering History.
            let mut seen = std::collections::HashSet::with_capacity(page.sessions.len());
            let mut unfiltered = Vec::with_capacity(page.sessions.len());
            for entry in &page.sessions {
                if seen.insert(entry.session_id.as_str()) {
                    unfiltered.push(entry.clone());
                }
            }
            self.collection += 1;
            self.unfiltered = Some(unfiltered);
        }
        if self.requested_query != self.query {
            return if history_open {
                self.start_request(None)
            } else {
                HistoryAction::None
            };
        }
        self.searching = false;
        match result {
            Ok(page)
                if page.sessions.len() <= 256
                    && (if self.requested_cursor.is_none() {
                        0
                    } else {
                        self.entries.len()
                    }) + page.sessions.len()
                        <= 4096 =>
            {
                if self.requested_cursor.is_none() {
                    self.entries.clear();
                    self.cursors.clear();
                    self.collection += 1;
                    self.selected = 0;
                    self.offset = 0;
                }
                if page
                    .next_cursor
                    .as_ref()
                    .is_some_and(|cursor| !self.cursors.insert(cursor.clone()))
                {
                    self.error = Some("Native history cursor did not advance.".into());
                } else {
                    if page.sessions.is_empty() {
                        self.collection += 1;
                    }
                    let mut seen: std::collections::HashSet<String> = self
                        .entries
                        .iter()
                        .map(|old| old.session_id.clone())
                        .collect();
                    for entry in page.sessions {
                        if seen.insert(entry.session_id.clone()) {
                            self.entries.push(entry);
                        }
                    }
                    self.loaded = true;
                    self.cursor = page.next_cursor;
                    self.error = None;
                    if self.query.trim().is_empty() {
                        // One bounded in-memory inventory survives filtered result replacement.
                        self.unfiltered = Some(self.entries.clone());
                    }
                }
            }
            Ok(_) => {
                self.error = Some(
                    "History display limit reached. Narrow the CLI search to continue.".into()
                );
            }
            Err(error) => {
                self.error = Some(error.to_string().chars().take(512).collect());
            }
        }
        HistoryAction::None
    }

    pub(crate) fn seed_recent(&mut self, entries: Vec<ProviderHistoryEntry>) {
        if self.unfiltered.is_none() && !entries.is_empty() {
            if self.entries.is_empty() && self.query.trim().is_empty() {
                self.entries = entries.clone();
            }
            self.unfiltered = Some(entries);
            self.collection = self.collection.wrapping_add(1);
        }
    }

    pub(crate) fn unfiltered_snapshot(&self, limit: usize) -> Option<Vec<ProviderHistoryEntry>> {
        self.unfiltered
            .as_ref()
            .map(|items| items.iter().take(limit).cloned().collect())
    }

    pub(crate) fn resolve_setup_recent(
        &self,
        action_id: &str,
        provider: Provider
    ) -> Result<(String, PathBuf, String), String> {
        let prefix = format!("setup-recent-{}-", self.collection);
        let index = action_id
            .strip_prefix(&prefix)
            .and_then(|value| value.parse::<usize>().ok())
            .ok_or("native locator expired")?;
        let entry = self
            ._source_entries()
            .get(index)
            .filter(|entry| entry.cwd.is_absolute())
            .ok_or("native locator expired")?;
        let title = _sanitized_entry_title(entry, provider);
        let session = entry.session_id.to_string();
        let directory = entry.cwd.clone();
        Ok((session, directory, title))
    }

    pub(crate) fn recent_setup_items(
        &self,
        provider: Provider,
        limit: usize
    ) -> Vec<(String, String)> {
        self._source_entries()
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.cwd.is_absolute())
            .take(limit)
            .map(|(index, entry)| {
                let action_id = format!("setup-recent-{}-{index}", self.collection);
                let title = _sanitized_entry_title(entry, provider);
                (action_id, title)
            })
            .collect()
    }

    fn _source_entries(&self) -> &[ProviderHistoryEntry] {
        self.unfiltered.as_deref().unwrap_or_else(|| {
            if self.query.trim().is_empty() {
                &self.entries
            } else {
                &[]
            }
        })
    }

    /// Handles a host `ViewEvent` targeting the `history` list view.
    pub(crate) fn event(
        &mut self,
        event: ViewEvent,
        provider: Provider
    ) -> Result<HistoryAction, String> {
        let View::List { list } = self.publication(provider) else {
            unreachable!()
        };
        match event {
            ViewEvent::SearchChanged { text, .. } => {
                nanika_protocol::validate_view_search_text(&text)?;
                if self.query == text {
                    return Ok(HistoryAction::None);
                }
                self.query = text;
                // Cached inventory is immediately usable; its refresh stays silent even
                // while an older filtered request is completing.
                self.searching = !self.query.trim().is_empty() || !self.restore_inventory();
                self.selected = 0;
                self.offset = 0;
                Ok(self.start_request(None))
            }
            ViewEvent::SelectionChanged {
                collection_id,
                index
            } if collection_id == list.collection_id && index < list.total() => {
                self.selected = index;
                Ok(HistoryAction::None)
            }
            ViewEvent::ListRangeChanged {
                collection_id,
                offset,
                count
            } if collection_id == list.collection_id
                && (offset < list.total() || (offset == 0 && list.total() == 0)) =>
            {
                self.offset = offset;
                self.count = count.get() as usize;
                if list.has_more && offset.saturating_add(count.get() as usize) >= list.total() {
                    return Ok(self.start_request(self.cursor.clone()));
                }
                Ok(HistoryAction::None)
            }
            ViewEvent::ActionInvoked {
                item_id: Some(item),
                action_id,
                invocation
            } => {
                if !list.item(&item).is_some_and(|item| {
                    item.actions.iter().any(|action| {
                        action.id == action_id && action.allows_invocation(invocation)
                    })
                }) {
                    return Err("history action is unavailable".into());
                }
                match action_id.as_str() {
                    "retry-history" => Ok(self.start_request(self.requested_cursor.clone())),
                    "load" => {
                        let index = item
                            .strip_prefix(&format!("session-{}-", self.collection))
                            .and_then(|value| value.parse::<usize>().ok())
                            .ok_or("invalid native locator")?;
                        let entry = self.entries.get(index).ok_or("native locator expired")?;
                        let title = _sanitized_entry_title(entry, provider);
                        self.error = None;
                        Ok(HistoryAction::Load {
                            session: entry.session_id.to_string(),
                            directory: entry.cwd.clone(),
                            title
                        })
                    }
                    _ => Err("history action is unavailable".into())
                }
            }
            _ => Err("invalid history event".into())
        }
    }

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

    pub(crate) fn publication(&self, provider: Provider) -> View {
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
                        muted: false,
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
                muted: false,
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

fn _sanitize_text(value: &str, max_chars: usize) -> Option<String> {
    if max_chars == 0 {
        return None;
    }
    let normalized: String = value
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    let mut out = String::new();
    let mut remaining = max_chars;
    for word in normalized.split_whitespace() {
        if !out.is_empty() {
            if remaining <= 1 {
                break;
            }
            out.push(' ');
            remaining -= 1;
        }
        for ch in word.chars() {
            if remaining == 0 {
                break;
            }
            out.push(ch);
            remaining -= 1;
        }
        if remaining == 0 {
            break;
        }
    }
    (!out.is_empty()).then_some(out)
}

fn _sanitized_entry_title(entry: &ProviderHistoryEntry, provider: Provider) -> String {
    entry
        .title
        .as_deref()
        .and_then(|title| _sanitize_text(title, 256))
        .unwrap_or_else(|| provider.name().into())
}
