use nanika_host::{OperationError, OperationErrorCode as Code};
use nanika_protocol::{NavigationEffect, View, ViewEvent};

use super::{
    ExtensionViewSnapshot, NavigationRoute, NavigationSnapshot, ReadTextRequest, ViewEventRequest,
    ViewOperation
};

pub(crate) const MAX_NAVIGATION_DEPTH: usize = 32;

#[derive(Default)]
pub(crate) struct NavigationState {
    pub(crate) stack: Vec<NavigationRoute>,
    pub(crate) revision: u64,
    error: Option<OperationError>,
    next_route_id: u64,
    _refresh_error: Option<(u64, OperationError)>,
    _revoked_text: std::collections::HashMap<u64, (u64, u64)>,
    _revocation_seq: u64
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
            current: Some(self.stack.last().map(|route| route.snapshot.clone())),
            conversation_input: self
                .stack
                .last()
                .and_then(NavigationRoute::conversation_input),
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

    pub(crate) fn clear_error(&mut self) -> bool {
        let operation = self.error.take();
        let refresh = self._refresh_error.take();
        let cleared = operation.is_some() || refresh.is_some();
        if cleared {
            self.revision += 1;
        }
        cleared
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
        Ok(&current.snapshot)
    }

    pub(crate) fn authorize_route(&self, route_id: u64) -> Result<&ExtensionViewSnapshot, String> {
        self.stack
            .last()
            .filter(|route| route.route_id == route_id)
            .map(|route| &route.snapshot)
            .ok_or_else(|| "The extension view changed. Use its current state.".to_owned())
    }

    pub(crate) fn authorize_text_read(
        &self,
        request: &ReadTextRequest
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
    ) -> bool {
        // Authority is bounded by the navigation stack, never by document history.
        self._revoked_text
            .retain(|id, _| self.stack.iter().any(|route| route.route_id == *id));
        let mut revoked = false;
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
                revoked = true;
            }
        }
        revoked
    }

    /// Queued input addresses stable item/action IDs in the current route. Its
    /// captured revision can precede completed selections or invalidations.
    /// A menu instead authorizes the exact snapshot from which it was opened.
    pub(crate) fn authorize_input(
        &self,
        request: &ViewEventRequest,
        menu_revision: Option<u64>
    ) -> Result<&ExtensionViewSnapshot, OperationError> {
        let route = self.authorize_route(request.route_id).map_err(|reason| {
            tracing::debug!(%reason, "view route changed before input authorization");
            OperationError::new(Code::ViewChanged)
        })?;
        if menu_revision.is_some_and(|revision| revision != route.revision) {
            return Err(OperationError::new(Code::ViewChanged));
        }
        if request.revision > route.revision {
            return Err(OperationError::new(Code::ViewChanged));
        }
        if let ViewOperation::Event { event } = &request.operation {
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

    pub(crate) fn admit_input(&mut self, request: &ViewEventRequest) -> Result<(), OperationError> {
        if let ViewOperation::Event {
            event: ViewEvent::Conversation { event }
        } = &request.operation
        {
            self.stack
                .iter_mut()
                .find(|route| route.route_id == request.route_id)
                .and_then(NavigationRoute::conversation_mut)
                .ok_or_else(|| OperationError::new(Code::ViewChanged))?
                .admit(event, request.revision)
                .map_err(|reason| {
                    tracing::debug!(%reason, "conversation input rejected");
                    OperationError::new(Code::ViewInteractionUnavailable)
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
        let route = self.authorize_route(route_id).map_err(|reason| {
            tracing::debug!(%reason, "conversation route changed");
            OperationError::new(Code::ViewChanged)
        })?;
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
        self.stack
            .iter_mut()
            .find(|route| route.route_id == route_id)
            .and_then(NavigationRoute::conversation_mut)
            .ok_or_else(|| OperationError::new(Code::ViewChanged))?
            .authorize_attachments(binding, parts)
            .map_err(|reason| {
                tracing::debug!(%reason, "attachment authorization route changed");
                OperationError::new(Code::ViewChanged)
            })
    }

    /// Return the currently visible conversation target for a native OS drag-and-drop.
    pub(crate) fn current_conversation_target(&self) -> Option<(u64, String)> {
        let route = self.stack.last()?;
        match route.view.as_ref() {
            View::Conversation { conversation } => {
                Some((route.route_id, conversation.binding.clone()))
            }
            _ => None
        }
    }

    /// Keep publication and route state in the same navigation critical section.
    pub(crate) fn replace_view(&mut self, route_id: u64, revision: u64, view: View) {
        if let Some(current) = self
            .stack
            .last_mut()
            .filter(|route| route.route_id == route_id)
        {
            current.replace_view(revision, view);
        }
    }

    pub(crate) fn complete_operation(&mut self, result: Result<(), OperationError>) -> u64 {
        self.error = result.err();
        self.revision += 1;
        self.revision
    }

    pub(crate) fn retain_live_routes(
        &mut self,
        mut keep: impl FnMut(&ExtensionViewSnapshot) -> bool
    ) -> bool {
        let previous = self.stack.len();
        self.stack.retain(|route| keep(&route.snapshot));
        let changed = self.stack.len() != previous;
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
    ) -> bool {
        let Some(current) = self
            .stack
            .last_mut()
            .filter(|route| route.route_id == route_id)
        else {
            return false;
        };
        let current_revision = current.revision;
        let changed = match result {
            Ok(view) => {
                let recovered = self._refresh_error.take().is_some();
                if let Some((revision, view)) = view {
                    current.replace_view(revision, view);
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
            self.revision = self.revision.saturating_add(1);
        }
        changed
    }

    pub(crate) fn apply(
        &mut self,
        extension: &nanika_host::RuntimeExtensionInfo,
        instance_id: u64,
        generation: u64,
        effect: NavigationEffect
    ) -> Result<(), OperationError> {
        let extension_id = extension.id.as_str();
        effect.validate().map_err(|reason| {
            tracing::warn!(%reason, extension_id, "invalid navigation effect");
            OperationError::new(Code::ExtensionProtocol)
        })?;
        match effect {
            NavigationEffect::None | NavigationEffect::Dismiss => {}
            NavigationEffect::Pop => {
                if self.stack.last().is_some_and(|route| {
                    route.extension_id == extension_id
                        && route.instance_id == instance_id
                        && route.generation == generation
                }) {
                    self.stack.pop();
                } else {
                    tracing::warn!(extension_id, "extension attempted to pop unowned view");
                    return Err(OperationError::new(Code::ViewChanged));
                }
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
                        tracing::warn!(
                            extension_id,
                            view_id,
                            "extension attempted to reveal unowned view"
                        );
                        OperationError::new(Code::ExtensionProtocol)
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
                    tracing::warn!(
                        extension_id,
                        view_id,
                        "extension attempted to reopen active view id"
                    );
                    return Err(OperationError::new(Code::ExtensionProtocol));
                }
                self.next_route_id += 1;
                self.stack.push(NavigationRoute::new(ExtensionViewSnapshot {
                    route_id: self.next_route_id,
                    extension_id: extension_id.to_owned(),
                    extension_name: extension.name.clone(),
                    resource_scope: extension.resource_scope.clone(),
                    extension_icon_url: crate::resource_protocol::package_icon_url(
                        &extension.id,
                        &extension.icon,
                        extension.icon_hash.as_deref()
                    ),
                    instance_id,
                    generation,
                    view_id,
                    revision,
                    view: std::sync::Arc::from(view)
                }));
            }
        }
        Ok(())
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

#[cfg(test)]
#[path = "../../tests/launcher/NavigationState.rs"]
mod tests;
