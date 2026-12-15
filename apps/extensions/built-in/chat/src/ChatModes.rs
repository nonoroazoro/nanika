use nanika_extension_chat::ProviderModes;
use nanika_protocol::{
    Action, ConversationSelect, ListItem, ListLayout, ListSection, ListSelection, ListView, View,
    ViewEvent, ViewFilterOption, message
};

/// Native mode choices stay session-scoped; no host preference overrides CLI defaults.
#[derive(Default)]
pub(crate) struct ChatModes {
    pub state: Option<ProviderModes>,
    pub pending: bool,
    query: String,
    selected: usize,
    collection: u64
}

impl ChatModes {
    pub(crate) fn replace(&mut self, state: Option<ProviderModes>) {
        self.pending = false;
        self.state = state.filter(|state| {
            state
                .available_modes
                .iter()
                .any(|mode| mode.id == state.current_mode_id)
                && state
                    .available_modes
                    .iter()
                    .map(|mode| &mode.id)
                    .collect::<std::collections::HashSet<_>>()
                    .len()
                    == state.available_modes.len()
                && !state.available_modes.is_empty()
                && state.available_modes.len() <= 32
                && state.available_modes.iter().all(|mode| {
                    !mode.id.is_empty()
                        && mode.id.len() <= 128
                        && !mode
                            .id
                            .chars()
                            .any(|ch| ch.is_control() || ch.is_whitespace())
                        && !mode.name.trim().is_empty()
                        && mode.name.chars().count() <= 128
                        && !mode.name.chars().any(char::is_control)
                        && mode.description.as_ref().is_none_or(|text| {
                            text.chars().count() <= 512 && !text.chars().any(char::is_control)
                        })
                })
        });
        self.collection += 1;
        self.selected = 0;
    }

    pub(crate) fn control(&self, enabled: bool) -> Option<ConversationSelect> {
        let state = self.state.as_ref()?;
        let options = state
            .available_modes
            .iter()
            .map(|mode| ViewFilterOption {
                value: mode.id.clone(),
                title: mode.name.clone().into(),
                group: None
            })
            .collect();
        Some(ConversationSelect {
            id: "mode".into(),
            title: "Mode".into(),
            selected_value: state.current_mode_id.clone(),
            options,
            summary_index: None,
            presentation: None,
            group: None,
            enabled
        })
    }

    pub(crate) fn publication(&self) -> View {
        let query = self.query.to_lowercase();
        let items: Vec<_> = self
            .state
            .iter()
            .flat_map(|state| {
                state
                    .available_modes
                    .iter()
                    .enumerate()
                    .filter(|(_, mode)| {
                        query.is_empty()
                            || mode.name.to_lowercase().contains(&query)
                            || mode.id.to_lowercase().contains(&query)
                            || mode
                                .description
                                .as_deref()
                                .is_some_and(|text| text.to_lowercase().contains(&query))
                    })
                    .map(|(index, mode)| {
                        let current = mode.id == state.current_mode_id;
                        let mut action = Action::primary(
                            "select-mode",
                            message(
                                if current {
                                    if self.pending {
                                        "mode-next-selected"
                                    } else {
                                        "mode-current"
                                    }
                                } else {
                                    "mode-select"
                                },
                                []
                            )
                        );
                        action.enabled = true;
                        action.icon = Some(nanika_protocol::ActionIcon::LockKeyhole);
                        ListItem {
                            id: format!("mode-{}-{index}", self.collection),
                            title: mode.name.clone().into(),
                            subtitle: if current {
                                Some(message(
                                    if self.pending {
                                        "mode-next-selected"
                                    } else {
                                        "mode-current"
                                    },
                                    []
                                ))
                            } else {
                                Some(mode.description.clone().unwrap_or_default().into())
                            },
                            icon: Some(nanika_protocol::ViewItemIcon::Terminal),
                            muted: false,
                            actions: vec![action]
                        }
                    })
            })
            .collect();
        let selection = (!items.is_empty()).then(|| {
            let index = self.selected.min(items.len() - 1);
            ListSelection {
                index,
                item: items[index].clone()
            }
        });
        View::List {
            list: Box::new(ListView {
                title: message("mode-title", []),
                search_placeholder: message("mode-search", []),
                search_text: self.query.clone(),
                empty_title: message("mode-title", []),
                empty_description: message("mode-unavailable", []),
                has_more: false,
                empty_loading: None,
                empty_configuration: None,
                layout: ListLayout::Plain,
                collection_id: format!("modes-{}", self.collection),
                selection,
                detail: None,
                filter: None,
                sections: vec![ListSection {
                    id: "modes".into(),
                    title: None,
                    offset: 0,
                    total: items.len(),
                    items
                }]
            })
        }
    }

    pub(crate) fn event(&mut self, event: ViewEvent) -> Result<Option<String>, String> {
        let View::List { list } = self.publication() else {
            unreachable!()
        };
        match event {
            ViewEvent::SearchChanged { text, .. } => {
                nanika_protocol::validate_view_search_text(&text)?;
                self.query = text;
                self.collection += 1;
                self.selected = 0;
            }
            ViewEvent::SelectionChanged {
                collection_id,
                index
            } if collection_id == list.collection_id && index < list.total() => {
                self.selected = index
            }
            ViewEvent::ListRangeChanged {
                collection_id,
                offset,
                ..
            } if collection_id == list.collection_id
                && (offset < list.total() || (offset == 0 && list.total() == 0)) => {}
            ViewEvent::ActionInvoked {
                item_id: Some(id),
                action_id,
                invocation
            } => {
                let item = list.item(&id).ok_or("Mode choice expired")?;
                if !item
                    .actions
                    .iter()
                    .any(|action| action.id == action_id && action.allows_invocation(invocation))
                {
                    return Err("Mode action is unavailable".into());
                }
                let index = id
                    .strip_prefix(&format!("mode-{}-", self.collection))
                    .and_then(|value| value.parse::<usize>().ok())
                    .ok_or("Invalid mode choice")?;
                return self
                    .state
                    .as_ref()
                    .and_then(|state| state.available_modes.get(index))
                    .map(|mode| Some(mode.id.to_string()))
                    .ok_or_else(|| "Mode choice expired".into());
            }
            _ => return Err("Invalid mode event".into())
        }
        Ok(None)
    }
}

#[cfg(test)]
#[path = "../tests/ChatModes.rs"]
mod tests;
