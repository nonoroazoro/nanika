use nanika_host::{OperationError, OperationErrorCode as Code};
use nanika_protocol::{NavigationEffect, View, ViewEvent};

use crate::{ExtensionViewSnapshot, NavigationSnapshot};

pub(crate) const MAX_NAVIGATION_DEPTH: usize = 32;

#[derive(Default)]
pub(crate) struct NavigationState {
    pub(crate) stack: Vec<ExtensionViewSnapshot>,
    pub(crate) revision: u64,
    pub(crate) busy: bool,
    error: Option<nanika_host::OperationError>,
    next_route_id: u64,
    _refresh_error: Option<(u64, OperationError)>,
    _revoked_text: std::collections::HashMap<u64, (u64, u64)>,
    _revocation_seq: u64,
    _conversations: std::collections::HashMap<u64, crate::ConversationAdmission>
}

impl NavigationState {
    pub(crate) fn preferred_window_size(
        &self,
        extensions: &[nanika_host::RuntimeExtensionInfo]
    ) -> nanika_host::PreferredWindowSize {
        self.stack
            .last()
            .and_then(|route| {
                extensions.iter().find(|info| {
                    info.id == route.extension_id
                        && info.enabled
                        && info.instance_id == Some(route.instance_id)
                })
            })
            .map(|info| info.preferred_window_size)
            .unwrap_or_default()
    }

    pub(crate) fn snapshot(&self) -> NavigationSnapshot {
        NavigationSnapshot {
            revision: self.revision,
            route_ids: self.stack.iter().map(|route| route.route_id).collect(),
            current: Some(self.stack.last().cloned()),
            conversation_input: self.stack.last().and_then(|route| {
                self._conversations
                    .get(&route.route_id)
                    .map(|admission| admission.snapshot(route.route_id))
            }),
            busy: self.busy,
            error: self.error.clone().or_else(|| {
                self._refresh_error
                    .as_ref()
                    .filter(|(route_id, _)| {
                        self.stack
                            .last()
                            .is_some_and(|route| route.route_id == *route_id)
                    })
                    .map(|(_, error)| error.clone())
            })
        }
    }

    pub(crate) fn clear_error(&mut self) {
        let operation = self.error.take();
        let refresh = self._refresh_error.take();
        if operation.is_some() || refresh.is_some() {
            self.revision += 1;
        }
    }

    pub(crate) fn begin(&mut self) -> Result<(), String> {
        if self.busy {
            return Err("An extension operation is still pending.".to_owned());
        }
        self.busy = true;
        self.error = None;
        self._refresh_error = None;
        self.revision += 1;
        Ok(())
    }

    pub(crate) fn authorize_view(
        &self,
        route_id: u64,
        revision: u64
    ) -> Result<&ExtensionViewSnapshot, String> {
        let current = self.stack.last().ok_or("No extension view is open.")?;
        if current.route_id != route_id || current.revision != revision {
            return Err("The extension view changed. Use its current state.".to_owned());
        }
        Ok(current)
    }

    pub(crate) fn authorize_route(&self, route_id: u64) -> Result<&ExtensionViewSnapshot, String> {
        self.stack
            .last()
            .filter(|route| route.route_id == route_id)
            .ok_or_else(|| "The extension view changed. Use its current state.".to_owned())
    }

    pub(crate) fn authorize_text_read(
        &self,
        request: &crate::ReadTextRequest
    ) -> Result<&ExtensionViewSnapshot, String> {
        request.read.validate()?;
        let route = self.authorize_route(request.route_id)?;
        self.authorize_text_revision(route.route_id, route.revision)?;
        let allowed = match &request.read {
            nanika_protocol::SourceRead::Text(read) => {
                _text_documents(&route.view).any(|document| read.matches(document))
            }
            nanika_protocol::SourceRead::Transcript(read) => {
                matches!(route.view.as_ref(), View::Conversation { conversation } if read.source().id == conversation.transcript.id && read.source().revision <= conversation.transcript.revision && read.source().count <= conversation.transcript.count)
            }
        };
        if !allowed {
            return Err("Text source is no longer published by the current view.".to_owned());
        }
        Ok(route)
    }

    pub(crate) fn authorize_text_revision(
        &self,
        route_id: u64,
        revision: u64
    ) -> Result<(), String> {
        if self
            ._revoked_text
            .get(&route_id)
            .is_some_and(|(revoked, _)| revision <= *revoked)
        {
            return Err("Text source authority was revoked. Wait for a refreshed view.".to_owned());
        }
        Ok(())
    }

    pub(crate) fn text_revocation_seq(&self, route_id: u64) -> Option<u64> {
        self._revoked_text.get(&route_id).map(|(_, seq)| *seq)
    }

    /// Revoke source before waiting for view refresh. Rechecking a read on delivery
    /// must reject late replies even while the visible route still has old metadata.
    pub(crate) fn revoke_text(
        &mut self,
        extension_id: &str,
        instance_id: u64,
        invalidation: &nanika_protocol::TextInvalidation
    ) {
        // Authority is bounded by the navigation stack, never by document history.
        self._revoked_text
            .retain(|id, _| self.stack.iter().any(|route| route.route_id == *id));
        for route in &self.stack {
            if route.extension_id != extension_id || route.instance_id != instance_id {
                continue;
            }
            if matches!(route.view.as_ref(), View::Conversation { .. }) && !invalidation.is_empty()
                || _text_documents(&route.view).any(|document| {
                    invalidation
                        .documents
                        .as_ref()
                        .is_none_or(|ids| ids.contains(&document.id))
                })
            {
                self._revocation_seq = self._revocation_seq.saturating_add(1);
                self._revoked_text
                    .insert(route.route_id, (route.revision, self._revocation_seq));
            }
        }
    }

    /// Queued input addresses stable item/action IDs in the current route. Its
    /// captured revision can precede completed selections or invalidations.
    /// A menu instead authorizes the exact snapshot from which it was opened.
    pub(crate) fn authorize_input(
        &self,
        request: &crate::ViewEventRequest,
        menu_revision: Option<u64>
    ) -> Result<&ExtensionViewSnapshot, OperationError> {
        let route = self
            .authorize_route(request.route_id)
            .map_err(|detail| OperationError::with_detail(Code::ViewChanged, detail))?;
        if menu_revision.is_some_and(|revision| revision != route.revision) {
            return Err(OperationError::new(Code::ViewChanged));
        }
        if request.revision > route.revision {
            return Err(OperationError::new(Code::ViewChanged));
        }
        if let crate::ViewOperation::Event { event } = &request.operation {
            // Confirmation applies to what the user reviewed, never a newer snapshot.
            if matches!(
                event,
                ViewEvent::ActionInvoked {
                    invocation: nanika_protocol::ActionInvocation::Confirmed,
                    ..
                } | ViewEvent::Conversation {
                    event: nanika_protocol::ConversationEvent::ActionInvoked {
                        invocation: nanika_protocol::ActionInvocation::Confirmed,
                        ..
                    }
                }
            ) && request.revision != route.revision
            {
                return Err(OperationError::new(Code::ConfirmationChanged));
            }
            authorize_view_event(&route.view, event)?;
        }
        Ok(route)
    }

    pub(crate) fn admit_input(
        &mut self,
        request: &crate::ViewEventRequest
    ) -> Result<(), OperationError> {
        if self.busy {
            return Err(OperationError::new(Code::OperationPending));
        }
        if let crate::ViewOperation::Event {
            event: ViewEvent::Conversation { event }
        } = &request.operation
        {
            self._conversations
                .get_mut(&request.route_id)
                .ok_or_else(|| OperationError::new(Code::ViewChanged))?
                .admit(event, request.revision)
                .map_err(|detail| {
                    OperationError::with_detail(Code::ViewInteractionUnavailable, detail)
                })?;
        }
        Ok(())
    }

    /// Authorize starting a host-owned file picker on the active conversation route.
    pub(crate) fn authorize_conversation_route(
        &self,
        route_id: u64,
        binding: &str
    ) -> Result<(), OperationError> {
        let route = self
            .authorize_route(route_id)
            .map_err(|detail| OperationError::with_detail(Code::ViewChanged, detail))?;
        match route.view.as_ref() {
            View::Conversation { conversation } if conversation.binding == binding => Ok(()),
            _ => Err(OperationError::new(Code::ViewChanged))
        }
    }

    /// Register host-verified file attachments on any live conversation route (including covered routes).
    pub(crate) fn authorize_attachments(
        &mut self,
        route_id: u64,
        binding: &str,
        parts: &[nanika_protocol::ConversationPromptPart]
    ) -> Result<(), OperationError> {
        if !self.stack.iter().any(|route| route.route_id == route_id) {
            return Err(OperationError::new(Code::ViewChanged));
        }
        self._conversations
            .get_mut(&route_id)
            .ok_or_else(|| OperationError::new(Code::ViewChanged))?
            .authorize_attachments(binding, parts)
            .map_err(|detail| OperationError::with_detail(Code::ViewChanged, detail))
    }

    /// Return the currently visible conversation target for a native OS drag-and-drop.
    pub(crate) fn current_conversation_target(&self) -> Option<(u64, String)> {
        if self.busy {
            return None;
        }
        let route = self.stack.last()?;
        match route.view.as_ref() {
            View::Conversation { conversation } => {
                Some((route.route_id, conversation.binding.clone()))
            }
            _ => None
        }
    }

    /// Keep publication and consent/replay authority in the same navigation critical section.
    pub(crate) fn replace_view(&mut self, route_id: u64, revision: u64, view: View) {
        if let Some(current) = self
            .stack
            .last_mut()
            .filter(|route| route.route_id == route_id)
        {
            current.view = std::sync::Arc::new(view);
            current.revision = revision;
            self._observe_conversations();
        }
    }

    pub(crate) fn finish(&mut self, result: Result<(), nanika_host::OperationError>) {
        self.busy = false;
        self.error = result.err();
        self.revision += 1;
    }

    pub(crate) fn retain_live_routes(
        &mut self,
        keep: impl FnMut(&ExtensionViewSnapshot) -> bool
    ) -> bool {
        let previous = self.stack.len();
        self.stack.retain(keep);
        let changed = self.stack.len() != previous;
        self._observe_conversations();
        self._revoked_text
            .retain(|id, _| self.stack.iter().any(|route| route.route_id == *id));
        if self
            ._refresh_error
            .as_ref()
            .is_some_and(|(id, _)| !self.stack.iter().any(|route| route.route_id == *id))
        {
            self._refresh_error = None;
        }
        if changed {
            self.revision = self.revision.saturating_add(1);
        }
        changed
    }

    /// Background refresh failures belong to the current route. A later refresh
    /// may clear its own failure, but must preserve a separate action failure.
    pub(crate) fn finish_refresh(
        &mut self,
        route_id: u64,
        result: Result<Option<(u64, View)>, OperationError>,
        revocation_seq: Option<u64>
    ) {
        let Some(current) = self
            .stack
            .last_mut()
            .filter(|route| route.route_id == route_id)
        else {
            return;
        };
        let current_revision = current.revision;
        let changed = match result {
            Ok(view) => {
                let recovered = self._refresh_error.take().is_some();
                if let Some((revision, view)) = view {
                    current.view = std::sync::Arc::new(view);
                    current.revision = revision;
                    true
                } else {
                    if let Some(expected_seq) = revocation_seq
                        && self._revoked_text.get(&route_id)
                            == Some(&(current_revision, expected_seq))
                    {
                        self._revoked_text.remove(&route_id);
                    }
                    recovered
                }
            }
            Err(error) => {
                let next = Some((route_id, error));
                let changed = self._refresh_error != next;
                self._refresh_error = next;
                changed
            }
        };
        if changed {
            self._observe_conversations();
            self.revision = self.revision.saturating_add(1);
        }
    }

    pub(crate) fn apply(
        &mut self,
        extension: &nanika_host::RuntimeExtensionInfo,
        instance_id: u64,
        generation: u64,
        effect: NavigationEffect
    ) -> Result<(), OperationError> {
        let extension_id = extension.id.as_str();
        effect
            .validate()
            .map_err(|detail| OperationError::with_detail(Code::ExtensionProtocol, detail))?;
        match effect {
            NavigationEffect::None => {}
            NavigationEffect::Dismiss => {}
            NavigationEffect::Pop => {
                self.stack.pop();
            }
            NavigationEffect::Promote { view_id } => {
                let index = self
                    .stack
                    .iter()
                    .position(|route| {
                        route.extension_id == extension_id
                            && route.instance_id == instance_id
                            && route.generation == generation
                            && route.view_id == view_id
                    })
                    .ok_or_else(|| {
                        OperationError::with_detail(
                            Code::ExtensionProtocol,
                            "The extension tried to reveal a view it does not own."
                        )
                    })?;
                let route = self.stack.remove(index);
                self.stack.retain(|candidate| {
                    candidate.extension_id != extension_id || candidate.instance_id != instance_id
                });
                self.stack.push(route);
            }
            NavigationEffect::Push {
                view_id,
                revision,
                view
            } => {
                if self.stack.len() >= MAX_NAVIGATION_DEPTH {
                    return Err(OperationError::new(Code::NavigationDepthReached));
                }
                if self
                    .stack
                    .iter()
                    .any(|route| route.extension_id == extension_id && route.view_id == view_id)
                {
                    return Err(OperationError::with_detail(
                        Code::ExtensionProtocol,
                        "The extension tried to reopen an active view id."
                    ));
                }
                self.next_route_id += 1;
                self.stack.push(ExtensionViewSnapshot {
                    route_id: self.next_route_id,
                    extension_id: extension_id.to_owned(),
                    extension_name: extension.name.clone(),
                    resource_scope: extension.resource_scope.clone(),
                    extension_icon_url: crate::resource_protocol::url(&format!(
                        "{}/package/{}{}",
                        extension.id,
                        extension.icon,
                        extension
                            .icon_hash
                            .as_ref()
                            .map(|hash| format!("?sha256={hash}"))
                            .unwrap_or_default()
                    )),
                    instance_id,
                    generation,
                    view_id,
                    revision,
                    view: std::sync::Arc::from(view)
                });
            }
        }
        self._observe_conversations();
        Ok(())
    }

    fn _observe_conversations(&mut self) {
        self._conversations.retain(|id, _| {
            self.stack.iter().any(|route| {
                route.route_id == *id && matches!(route.view.as_ref(), View::Conversation { .. })
            })
        });
        for route in &self.stack {
            if let View::Conversation { conversation } = route.view.as_ref() {
                self._conversations
                    .entry(route.route_id)
                    .or_default()
                    .observe(conversation, route.revision);
            }
        }
    }
}

pub(crate) fn authorize_view_event(view: &View, event: &ViewEvent) -> Result<(), OperationError> {
    let valid = match (view, event) {
        (View::Conversation { conversation }, ViewEvent::Conversation { event }) => {
            event.validate_for(conversation).is_ok()
        }
        (_, ViewEvent::Resumed) => true,
        (
            View::List { .. },
            ViewEvent::SearchChanged {
                text,
                minimum_items
            }
        ) => {
            nanika_protocol::validate_view_search_text(text).is_ok()
                && minimum_items.get() as usize <= nanika_protocol::MAX_VIEW_ITEMS
        }
        (
            View::List { list },
            ViewEvent::SelectionChanged {
                collection_id,
                index
            }
        ) => collection_id == &list.collection_id && *index < list.total(),
        (
            View::List { list },
            ViewEvent::FilterChanged {
                filter_id,
                value,
                minimum_items
            }
        ) => {
            minimum_items.get() as usize <= nanika_protocol::MAX_VIEW_ITEMS
                && list.filter.as_ref().is_some_and(|filter| {
                    &filter.id == filter_id
                        && filter.options.iter().any(|option| &option.value == value)
                })
        }
        (
            View::List { list },
            ViewEvent::ListRangeChanged {
                collection_id,
                offset,
                count
            }
        ) => {
            collection_id == &list.collection_id
                && count.get() as usize <= nanika_protocol::MAX_VIEW_ITEMS
                && (*offset < list.total() || (*offset == 0 && list.total() == 0))
        }
        (
            View::List { list },
            ViewEvent::ActionInvoked {
                item_id: Some(item_id),
                action_id,
                invocation
            }
        ) => list.item(item_id).is_some_and(|item| {
            item.actions
                .iter()
                .any(|action| &action.id == action_id && action.allows_invocation(*invocation))
        }),
        (
            View::Detail { detail },
            ViewEvent::ActionInvoked {
                item_id: None,
                action_id,
                invocation
            }
        ) => detail
            .actions
            .iter()
            .any(|action| &action.id == action_id && action.allows_invocation(*invocation)),
        _ => false
    };
    if valid {
        Ok(())
    } else {
        Err(OperationError::new(Code::ViewInteractionUnavailable))
    }
}

fn _text_documents(view: &View) -> impl Iterator<Item = &nanika_protocol::TextDocument> {
    let detail = match view {
        View::List { list } => list.detail.as_ref(),
        View::Detail { detail } => Some(detail),
        View::Conversation { .. } => None
    };
    detail
        .and_then(|detail| match &detail.content {
            nanika_protocol::DetailContent::Text { document, .. } => Some(document),
            _ => None
        })
        .into_iter()
}
