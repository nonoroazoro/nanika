use nanika_extension_chat::ProviderModes;
use nanika_protocol::{
    Action, ListItem, ListLayout, ListSection, ListSelection, ListView, View, ViewEvent, message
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
                    !mode.id.to_string().is_empty()
                        && mode.id.to_string().len() <= 128
                        && !mode.id.to_string().chars().any(char::is_control)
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

    pub(crate) fn publication(&self, provider: nanika_extension_chat::Provider) -> View {
        let adapter = provider.adapter().ok();
        let items: Vec<_> = self
            .state
            .iter()
            .flat_map(|state| {
                state
                    .available_modes
                    .iter()
                    .enumerate()
                    .filter(|(_, mode)| {
                        mode.name
                            .to_lowercase()
                            .contains(&self.query.to_lowercase())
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
                        let copy = adapter.and_then(|adapter| adapter.mode_copy(mode.id.as_ref()));
                        ListItem {
                            id: format!("mode-{}-{index}", self.collection),
                            title: copy
                                .as_ref()
                                .map(|(title, _)| title.clone())
                                .unwrap_or_else(|| mode.name.clone().into()),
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
                                Some(copy.map(|(_, description)| description).unwrap_or_else(
                                    || mode.description.clone().unwrap_or_default().into()
                                ))
                            },
                            icon: Some(nanika_protocol::ViewItemIcon::Terminal),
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

    pub(crate) fn event(
        &mut self,
        event: ViewEvent,
        provider: nanika_extension_chat::Provider
    ) -> Result<Option<String>, String> {
        let View::List { list } = self.publication(provider) else {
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
