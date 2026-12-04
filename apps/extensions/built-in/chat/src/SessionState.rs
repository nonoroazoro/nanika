use crate::{Provider, SavedProviderSession, SessionStateChange};
use nanika_protocol::{
    ExtensionStateRequest as Request, ExtensionStateResponse as Response, Message
};

/// One bounded, acknowledged locator document. Failed writes retain the same native ID.
#[derive(Default)]
pub struct SessionState {
    pub saved: Option<SavedProviderSession>,
    pub preferred: Option<Provider>,
    _desired_preferred: Option<Provider>,
    _desired: Option<Option<SavedProviderSession>>,
    _revision: u64,
    _loaded: bool,
    _sequence: u64,
    _pending: Option<(String, bool)>,
    _request: Option<Message>,
    _conflicts: u8,
    _queued_selection: Option<Option<SavedProviderSession>>,
    _queued_preferred: Option<Provider>
}

impl SessionState {
    pub fn loaded(&self) -> bool {
        self._loaded
    }

    /// Persist an explicit supported-provider choice even before a native session exists.
    pub fn select_provider(&mut self, provider: Provider) -> Result<(), &'static str> {
        if provider.adapter().is_ok() && self.pending() {
            self._queued_preferred = Some(provider);
            return Ok(());
        }
        if provider.adapter().is_err()
            || !self._loaded
            || self.pending()
            || self._desired.is_some()
            || self._desired_preferred.is_some()
        {
            return Err("Provider selection is not ready.");
        }
        if self.preferred != Some(provider) {
            self._desired_preferred = Some(provider);
            self._conflicts = 0;
            self._replace();
        }
        Ok(())
    }

    pub fn pending(&self) -> bool {
        self._pending.is_some()
    }

    pub fn read(&mut self) -> Result<(), &'static str> {
        if self._pending.is_some() {
            return Err("Session state request is already pending.");
        }
        self._queue(Request::Read {});
        Ok(())
    }

    pub fn save(&mut self, selected: SavedProviderSession) -> Result<(), &'static str> {
        selected.validate()?;
        if self.pending() {
            self._queued_selection = Some(Some(selected));
            return Ok(());
        }
        if !self._loaded
            || self._pending.is_some()
            || self._desired.is_some()
            || self._desired_preferred.is_some()
        {
            return Err("Session state is not ready for another selection.");
        }
        self._desired = Some(Some(selected));
        self._conflicts = 0;
        self._replace();
        Ok(())
    }

    /// Clear only Nanika's selection when the user opens an unsent draft.
    pub fn clear_selection(&mut self) -> Result<(), &'static str> {
        if self.pending() {
            self._queued_selection = Some(None);
            return Ok(());
        }
        if !self._loaded
            || self.pending()
            || self._desired.is_some()
            || self._desired_preferred.is_some()
        {
            return Err("Session selection write is pending.");
        }
        self._desired = Some(None);
        self._conflicts = 0;
        self._replace();
        Ok(())
    }

    /// An uncertain acknowledgement is reconciled by reading before attempting another write.
    pub fn retry(&mut self) -> Result<(), &'static str> {
        if self._pending.is_some() {
            return Err("Session state request is already pending.");
        }
        self._conflicts = 0;
        self.read()
    }

    pub fn expire(&mut self) -> bool {
        self._request = None;
        self._pending.take().is_some()
    }

    pub fn take_request(&mut self) -> Option<Message> {
        self._request.take()
    }

    pub fn receive(
        &mut self,
        request_id: &str,
        response: Response
    ) -> Option<Result<SessionStateChange, String>> {
        let (expected, reading) = self._pending.as_ref()?;
        if expected != request_id {
            return None;
        }
        let reading = *reading;
        self._pending = None;
        let result = match response {
            Response::Read {
                revision,
                value,
                schema_version
            } if reading => {
                if schema_version != 1 {
                    return Some(Err("Unsupported session state version.".into()));
                }
                let decoded = Self::_decode(value);
                let selected = match decoded {
                    Ok::<_, &'static str>(selected) => selected,
                    Err(error) => return Some(Err(error.into()))
                };
                if revision > 9_007_199_254_740_991 {
                    return Some(Err("Invalid session state revision.".into()));
                }
                // Reconcile a lost acknowledgement without overwriting a locator
                // committed by another owner since our last observed state.
                let selection_changed = self._desired.is_some()
                    && self.saved != selected.0
                    && self._desired.as_ref() != Some(&selected.0);
                self._revision = revision;
                self._loaded = true;
                (self.saved, self.preferred) = selected;
                if selection_changed {
                    return Some(Err("Another conversation was selected. Retry saving only if you want to replace that selection.".into()));
                }
                if self._desired.is_none() && self._desired_preferred.is_none() {
                    Some(Ok(SessionStateChange::Loaded))
                } else if self._desired.as_ref().is_none_or(|desired| desired == &self.saved)
                    && self._desired_preferred.is_none_or(|desired| Some(desired) == self.preferred)
                {
                    self._desired = None;
                    self._desired_preferred = None;
                    Some(Ok(SessionStateChange::Saved))
                } else {
                    self._replace();
                    None
                }
            }
            Response::Replaced { revision } if !reading && revision <= 9_007_199_254_740_991 && revision == self._revision + 1 => {
                self._revision = revision;
                if let Some(selected) = self._desired.take() {
                    self.saved = selected;
                }
                if let Some(preferred) = self._desired_preferred.take() {
                    self.preferred = Some(preferred);
                }
                Some(Ok(SessionStateChange::Saved))
            }
            Response::Conflict { .. } if !reading && self._conflicts == 0 => {
                // Selection remains blocked while reconciling this same user intent once.
                self._conflicts += 1;
                self._queue(Request::Read {});
                None
            }
            Response::Conflict { .. } => Some(Err("Session selection changed concurrently. Retry saving this selection.".into())),
            Response::Failed { .. } => Some(Err("Session selection could not be saved or restored. Retry without creating a new conversation.".into())),
            _ => Some(Err("Invalid session state acknowledgement.".into()))
        };
        if result.as_ref().is_some_and(|result| result.is_ok()) {
            self._flush_queued();
        }
        result
    }

    // Coalesce only selection metadata; never coalesce or replay user prompts.
    fn _flush_queued(&mut self) {
        let selected = self._queued_selection.take();
        let preferred = self._queued_preferred.take();
        if selected.is_some() || preferred.is_some() {
            self._desired = selected;
            self._desired_preferred = preferred;
            self._conflicts = 0;
            self._replace();
        }
    }

    fn _replace(&mut self) {
        // Merge only the user's pending fields, preserving unrelated state after a conflict.
        let mut value = serde_json::Map::new();
        if let Some(selected) = self._desired.as_ref().unwrap_or(&self.saved).as_ref() {
            value.insert("selectedSession".into(), serde_json::json!(selected));
        }
        if let Some(preferred) = self._desired_preferred.or(self.preferred) {
            value.insert("preferredProvider".into(), serde_json::json!(preferred));
        }
        let value = serde_json::Value::Object(value);
        self._queue(Request::Replace {
            expected_revision: self._revision,
            value
        });
    }

    fn _queue(&mut self, request: Request) {
        self._sequence += 1;
        let id = format!("chat-state-{}", self._sequence);
        self._pending = Some((id.clone(), matches!(request, Request::Read {})));
        self._request = Some(Message::StateRequest {
            request_id: id,
            request
        });
    }

    fn _decode(
        value: serde_json::Value
    ) -> Result<(Option<SavedProviderSession>, Option<Provider>), &'static str> {
        let object = value.as_object().ok_or("Invalid saved session state.")?;
        if object
            .keys()
            .any(|key| !matches!(key.as_str(), "selectedSession" | "preferredProvider"))
        {
            return Err("Invalid saved session fields.");
        }
        let selected = object
            .get("selectedSession")
            .map(|value| {
                let selected: SavedProviderSession = serde_json::from_value(value.clone())
                    .map_err(|_| "Invalid saved native session.")?;
                selected.validate()?;
                Ok::<_, &'static str>(selected)
            })
            .transpose()?;
        let preferred = object
            .get("preferredProvider")
            .map(|value| {
                serde_json::from_value::<Provider>(value.clone())
                    .map_err(|_| "Unknown saved session provider.")
            })
            .transpose()?;
        if preferred.is_some_and(|provider| provider.adapter().is_err()) {
            return Err("Unsupported saved session provider.");
        }
        Ok((selected, preferred))
    }
}
