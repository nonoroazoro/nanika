use crate::{Provider, SavedProviderSession, SessionStateChange};
use nanika_extension_sdk::{StateChange, StateClient, StateDocument, StateError, StateReconcile};
use nanika_protocol::{ExtensionStateResponse as Response, Message};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct _ChatStateDocument {
    saved: Option<SavedProviderSession>,
    preferred: Option<Provider>
}

#[derive(Debug, Clone, Default)]
struct _ChatStatePatch {
    selection: Option<Option<SavedProviderSession>>,
    preferred: Option<Provider>
}

impl StateDocument for _ChatStateDocument {
    type Patch = _ChatStatePatch;

    fn decode(value: serde_json::Value) -> Result<Self, String> {
        let object = value.as_object().ok_or("Invalid saved session state.")?;
        if object
            .keys()
            .any(|key| !matches!(key.as_str(), "selectedSession" | "preferredProvider"))
        {
            return Err("Invalid saved session fields.".into());
        }
        let saved = object
            .get("selectedSession")
            .map(|value| {
                let selected: SavedProviderSession = serde_json::from_value(value.clone())
                    .map_err(|_| "Invalid saved native session.")?;
                selected.validate().map_err(str::to_owned)?;
                Ok::<_, String>(selected)
            })
            .transpose()?;
        let preferred = object
            .get("preferredProvider")
            .map(|value| {
                serde_json::from_value::<Provider>(value.clone())
                    .map_err(|_| "Unknown saved session provider.".to_owned())
            })
            .transpose()?;
        if preferred.is_some_and(|provider| provider.adapter().is_err()) {
            return Err("Unsupported saved session provider.".into());
        }
        Ok(Self { saved, preferred })
    }

    fn encode(&self, pending: Option<&Self::Patch>) -> serde_json::Value {
        let mut map = serde_json::Map::new();
        let selected = match pending.and_then(|patch| patch.selection.as_ref()) {
            Some(selected) => selected.as_ref(),
            None => self.saved.as_ref()
        };
        if let Some(selected) = selected {
            map.insert("selectedSession".into(), serde_json::json!(selected));
        }
        let preferred = pending.and_then(|patch| patch.preferred).or(self.preferred);
        if let Some(preferred) = preferred {
            map.insert("preferredProvider".into(), serde_json::json!(preferred));
        }
        serde_json::Value::Object(map)
    }

    fn apply_patch(&mut self, patch: Self::Patch) {
        if let Some(selection) = patch.selection {
            self.saved = selection;
        }
        if let Some(preferred) = patch.preferred {
            self.preferred = Some(preferred);
        }
    }

    fn merge_patches(existing: &mut Self::Patch, incoming: Self::Patch) {
        if let Some(selection) = incoming.selection {
            existing.selection = Some(selection);
        }
        if let Some(preferred) = incoming.preferred {
            existing.preferred = Some(preferred);
        }
    }

    fn reconcile(&self, remote: &Self, pending: &Self::Patch) -> Result<StateReconcile, String> {
        if let Some(desired) = &pending.selection
            && self.saved != remote.saved
            && desired != &remote.saved
        {
            return Err(
                "Another conversation was selected. Retry saving only if you want to replace that selection."
                    .into()
            );
        }
        let selection_ok = pending
            .selection
            .as_ref()
            .is_none_or(|desired| desired == &remote.saved);
        let preferred_ok = pending
            .preferred
            .is_none_or(|desired| Some(desired) == remote.preferred);
        if selection_ok && preferred_ok {
            Ok(StateReconcile::AlreadyApplied)
        } else {
            Ok(StateReconcile::RetryWrite)
        }
    }
}

/// One bounded, acknowledged locator document. Failed writes retain the same native ID.
pub struct SessionState {
    pub saved: Option<SavedProviderSession>,
    pub preferred: Option<Provider>,
    _client: StateClient<_ChatStateDocument>,
    _failed: bool
}

impl Default for SessionState {
    fn default() -> Self {
        Self {
            saved: None,
            preferred: None,
            _client: StateClient::new("chat-state"),
            _failed: false
        }
    }
}

impl SessionState {
    pub fn loaded(&self) -> bool {
        self._client.loaded()
    }

    /// Persist an explicit supported-provider choice even before a native session exists.
    pub fn select_provider(&mut self, provider: Provider) -> Result<(), &'static str> {
        let blocked = self._failed || self._client.has_unreconciled_write();
        if provider.adapter().is_err() || (!self._client.pending() && (!self.loaded() || blocked)) {
            return Err("Provider selection is not ready.");
        }
        if !self._client.pending() && !blocked && self.preferred == Some(provider) {
            return Ok(());
        }
        self._client
            .update(_ChatStatePatch {
                preferred: Some(provider),
                ..Default::default()
            })
            .map_err(|_| "Provider selection is not ready.")
    }

    pub fn pending(&self) -> bool {
        self._client.pending()
    }

    pub fn read(&mut self) -> Result<(), &'static str> {
        self._failed = false;
        self._client
            .read()
            .map_err(|_| "Session state request is already pending.")
    }

    pub fn save(&mut self, selected: SavedProviderSession) -> Result<(), &'static str> {
        selected.validate()?;
        if !self._client.pending() && (!self.loaded() || self._failed) {
            return Err("Session state is not ready for another selection.");
        }
        self._client
            .update(_ChatStatePatch {
                selection: Some(Some(selected)),
                ..Default::default()
            })
            .map_err(|_| "Session state is not ready for another selection.")
    }

    /// Clear only Nanika's selection when the user opens an unsent draft.
    pub fn clear_selection(&mut self) -> Result<(), &'static str> {
        if !self._client.pending() && (!self.loaded() || self._failed) {
            return Err("Session selection write is pending.");
        }
        self._client
            .update(_ChatStatePatch {
                selection: Some(None),
                ..Default::default()
            })
            .map_err(|_| "Session selection write is pending.")
    }

    /// An uncertain acknowledgement is reconciled by reading before attempting another write.
    pub fn retry(&mut self) -> Result<(), &'static str> {
        self._failed = false;
        self._client
            .retry()
            .map_err(|_| "Session state request is already pending.")
    }

    pub fn expire(&mut self) -> bool {
        let expired = self._client.expire();
        if expired {
            self._failed = true;
        }
        expired
    }

    pub fn take_request(&mut self) -> Option<Message> {
        self._client.take_request()
    }

    pub fn receive(
        &mut self,
        request_id: &str,
        response: Response
    ) -> Option<Result<SessionStateChange, String>> {
        let outcome = self._client.receive(request_id, response);
        if let Some(doc) = self._client.document() {
            self.saved = doc.saved.clone();
            self.preferred = doc.preferred;
        }
        let outcome = outcome?;
        match outcome {
            Ok(StateChange::Loaded) => {
                self._failed = false;
                Some(Ok(SessionStateChange::Loaded))
            }
            Ok(StateChange::Saved) => {
                self._failed = false;
                Some(Ok(SessionStateChange::Saved))
            }
            Err(error) => {
                self._failed = true;
                Some(Err(match error {
                    StateError::UnsupportedSchemaVersion => {
                        "Unsupported session state version.".into()
                    }
                    StateError::InvalidRevision => "Invalid session state revision.".into(),
                    StateError::ConcurrentConflict => {
                        "Session selection changed concurrently. Retry saving this selection.".into()
                    }
                    StateError::HostOperationFailed => {
                        "Session selection could not be saved or restored. Retry without creating a new conversation."
                            .into()
                    }
                    StateError::InvalidAcknowledgement => {
                        "Invalid session state acknowledgement.".into()
                    }
                    StateError::Decode(detail) | StateError::Reconcile(detail) => detail
                }))
            }
        }
    }
}
