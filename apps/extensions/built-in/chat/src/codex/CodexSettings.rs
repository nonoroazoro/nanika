use super::{CodexConnection, models::CodexModelSpec, updates};
use futures_lite::io::{AsyncRead, AsyncWrite};
use nanika_extension_chat::{ProviderModes, ProviderSelect};
use nanika_protocol::{ViewMetadata, message};
use serde_json::{Value, json};
use std::{io, path::PathBuf};

/// An acknowledged native snapshot. Catalog choices never replace effective settings.
#[derive(Clone)]
pub(super) struct CodexSettings {
    _snapshot: Value,
    _models: Vec<CodexModelSpec>,
    _pending_model: Option<String>,
    _pending_effort: Option<String>,
    _pending_mode: Option<String>
}

pub(super) fn codex_modes(current: &str, include_custom: bool) -> ProviderModes {
    let mut modes = vec![
        crate::ProviderMode::new("read-only", "Read-only")
            .description("Read files; request approval for actions outside the sandbox."),
        crate::ProviderMode::new("workspace-write", "Workspace write").description(
            "Write in the workspace and configured writable roots; request approval for broader access."
        ),
        crate::ProviderMode::new("danger-full-access", "Full access")
            .description("No filesystem or network sandbox. Commands run without approval.")
    ];
    if include_custom || current == "custom" {
        modes.insert(
            0,
            crate::ProviderMode::new("custom", "CLI configuration")
                .description("The current native policy, including custom restrictions.")
        );
    }
    ProviderModes::new(current, modes)
}

impl CodexSettings {
    pub(super) fn new(snapshot: Value) -> io::Result<Self> {
        updates::identifier(&snapshot, "model")?;
        updates::identifier(&snapshot, "modelProvider")?;
        let directory = PathBuf::from(updates::string(&snapshot, "cwd")?);
        let mut retained = serde_json::Map::new();
        for key in [
            "model",
            "modelProvider",
            "cwd",
            "approvalPolicy",
            "approvalsReviewer",
            "reasoningEffort",
            "sandbox"
        ] {
            retained.insert(
                key.into(),
                snapshot.get(key).cloned().unwrap_or(Value::Null)
            );
        }
        retained.insert(
            "thread".into(),
            json!({
                "id": updates::identifier(
                    snapshot
                        .get("thread")
                        .ok_or_else(|| io::Error::other("Native settings have no thread."))?,
                    "id"
                )?
            })
        );
        // Thread previews and transcript metadata are not configuration state.
        let snapshot = Value::Object(retained);
        if !directory.is_absolute() || serde_json::to_vec(&snapshot)?.len() > 65_536 {
            return Err(io::Error::other("Invalid native settings snapshot."));
        }
        let settings = Self {
            _snapshot: snapshot,
            _models: Vec::new(),
            _pending_model: None,
            _pending_effort: None,
            _pending_mode: None
        };
        settings.metadata()?;
        Ok(settings)
    }

    pub(super) async fn load_models<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
        &mut self,
        connection: &mut CodexConnection<R, W>,
        request: &mut u32
    ) -> io::Result<()> {
        self._models = super::models::load(connection, request).await?.0;
        Ok(())
    }

    pub(super) fn controls(&self) -> io::Result<Vec<ProviderSelect>> {
        let native = updates::identifier(&self._snapshot, "model")?;
        let model = self._pending_model.as_deref().unwrap_or(native);
        let effort = self._effective_effort();
        Ok(super::models::build_controls(
            &self._models,
            model,
            Some(native),
            effort.as_deref()
        ))
    }

    pub(super) fn modes(&self) -> io::Result<ProviderModes> {
        let current = self._pending_mode.as_deref().unwrap_or(self._mode());
        Ok(codex_modes(current, self._mode() == "custom"))
    }

    pub(super) fn metadata(&self) -> io::Result<Vec<ViewMetadata>> {
        let sandbox = self
            ._snapshot
            .get("sandbox")
            .ok_or_else(|| io::Error::other("Native settings have no sandbox policy."))?;
        let kind = updates::string(sandbox, "type")?;
        let sandbox_label = match kind {
            "readOnly" => "policy-read-only",
            "workspaceWrite" => "policy-workspace",
            "dangerFullAccess" => "policy-full-access",
            "externalSandbox" => "policy-external",
            _ => return Err(io::Error::other("Unknown native sandbox policy."))
        };
        let approval = self
            ._snapshot
            .get("approvalPolicy")
            .ok_or_else(|| io::Error::other("Native settings have no approval policy."))?;
        let approval_label = match approval.as_str() {
            Some("untrusted") => message("policy-approval-untrusted", []),
            Some("on-request") => message(
                "policy-approval-request",
                [("provider".into(), "Codex".into())]
            ),
            Some("never") => message("policy-approval-never", []),
            None if approval.get("granular").is_some_and(Value::is_object) => {
                message("policy-approval-custom", [])
            }
            _ => return Err(io::Error::other("Unknown native approval policy."))
        };
        let entries = vec![
            ("context-sandbox", message(sandbox_label, [])),
            ("context-approval", approval_label),
        ];
        Ok(entries
            .into_iter()
            .map(|(title, value)| ViewMetadata {
                copyable: None,
                tone: None,
                title: message(title, []),
                value: value.into()
            })
            .collect())
    }

    pub(super) fn pending(&self) -> bool {
        self._pending_model.is_some()
            || self._pending_effort.is_some()
            || self._pending_mode.is_some()
    }

    /// Selection is intent for the next admitted prompt, not a claim of native mutation.
    /// Codex does not persist an empty thread, so reloading it to change options is invalid.
    pub(super) fn stage(
        &mut self,
        model: Option<&str>,
        effort: Option<&str>,
        mode: Option<&str>
    ) -> io::Result<()> {
        if let Some(model) = model {
            if !self._models.iter().any(|choice| choice.id == model)
                && self._snapshot["model"] != model
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Native model choice expired."
                ));
            }
            self._pending_model = (self._snapshot["model"] != model).then(|| model.into());
            // Clamp or reset staged effort when switching to a model with a different effort catalog.
            if effort.is_none() {
                let active_effort = self._effective_effort();
                self._clamp_effort_for_model(model, active_effort.as_deref());
            }
        }
        if let Some(effort) = effort {
            let active_model = self
                ._pending_model
                .as_deref()
                .unwrap_or_else(|| self._snapshot["model"].as_str().unwrap_or_default());
            let spec = self
                ._models
                .iter()
                .find(|choice| choice.id == active_model)
                .filter(|spec| !spec.efforts.is_empty());
            let Some(spec) = spec else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Native reasoning effort choice is unavailable."
                ));
            };
            if !spec.efforts.iter().any(|choice| choice.value == effort) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Native reasoning effort choice expired."
                ));
            }
            self._pending_effort = (self._native_effort() != Some(effort)).then(|| effort.into());
        }
        if let Some(mode) = mode {
            if !matches!(mode, "read-only" | "workspace-write" | "danger-full-access")
                && mode != self._mode()
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Native mode choice expired."
                ));
            }
            self._pending_mode = (mode != self._mode()).then(|| mode.into());
        }
        Ok(())
    }

    /// Only explicit choices are sent. Omitted settings keep the native thread's exact
    /// policy, including custom roots, managed profiles, and reviewer.
    pub(super) fn turn_params(&self, thread: &str, text: crate::ProviderPrompt) -> Value {
        let mut params = json!({"threadId":thread,"input":super::prompt::input(&text)});
        if let Some(model) = &self._pending_model {
            params["model"] = json!(model);
        }
        if let Some(effort) = &self._pending_effort {
            params["effort"] = json!(effort);
        }
        if let Some(mode) = &self._pending_mode {
            params["approvalPolicy"] = json!(if mode == "danger-full-access" {
                "never"
            } else {
                "on-request"
            });
            params["sandboxPolicy"] = self._requested_sandbox().unwrap();
        }
        params
    }

    /// Native state and next-turn selection are independent: a late snapshot may
    /// confirm an older turn without consuming a newer user choice.
    pub(super) fn confirm(&self, snapshot: Value) -> io::Result<Self> {
        let mut next = Self::new(snapshot)?;
        if next._snapshot.pointer("/thread/id") != self._snapshot.pointer("/thread/id")
            || next._snapshot.get("cwd") != self._snapshot.get("cwd")
            || next._snapshot.get("modelProvider") != self._snapshot.get("modelProvider")
        {
            return Err(io::Error::other(
                "Native settings changed the session identity."
            ));
        }
        next._models = self._models.clone();
        next._pending_model = self
            ._pending_model
            .clone()
            .filter(|model| next._snapshot["model"] != *model);
        let effective_model = next
            ._pending_model
            .as_deref()
            .or_else(|| next._snapshot["model"].as_str());
        next._pending_effort = self
            ._pending_effort
            .clone()
            .filter(|effort| next._native_effort() != Some(effort.as_str()))
            .filter(|effort| {
                effective_model
                    .and_then(|model| next._models.iter().find(|choice| choice.id == model))
                    .is_none_or(|spec| spec.efforts.iter().any(|choice| choice.value == *effort))
            });
        next._pending_mode = self._pending_mode.clone().filter(|mode| {
            let approval = if mode == "danger-full-access" {
                "never"
            } else {
                "on-request"
            };
            next._mode() != mode
                || next._snapshot["approvalPolicy"] != approval
                || self
                    ._requested_sandbox()
                    .is_some_and(|policy| next._snapshot["sandbox"] != policy)
        });
        Ok(next)
    }

    pub(super) fn notification(&self, thread: &str, settings: &Value) -> io::Result<Self> {
        let mut snapshot = settings.clone();
        snapshot["thread"] = json!({"id":thread});
        snapshot["sandbox"] = snapshot
            .get("sandboxPolicy")
            .cloned()
            .unwrap_or(Value::Null);
        self.confirm(snapshot)
    }

    pub(super) fn event(&self, session: &str) -> io::Result<crate::session::SessionEvent> {
        Ok(crate::session::SessionEvent::Configured {
            session: session.into(),
            config: self.controls()?,
            modes: Some(self.modes()?),
            metadata: self.metadata()?,
            pending: self.pending()
        })
    }

    fn _native_effort(&self) -> Option<&str> {
        self._snapshot
            .get("reasoningEffort")
            .and_then(Value::as_str)
            .filter(|val| !val.trim().is_empty())
    }

    fn _effective_effort(&self) -> Option<String> {
        self._pending_effort
            .clone()
            .or_else(|| self._native_effort().map(str::to_owned))
    }

    fn _clamp_effort_for_model(
        &mut self,
        model: &str,
        active_effort: Option<&str>
    ) -> Option<Option<String>> {
        if let Some(spec) = self._models.iter().find(|choice| choice.id == model) {
            let supported = active_effort
                .is_some_and(|val| spec.efforts.iter().any(|choice| choice.value == val));
            if !supported {
                self._pending_effort = spec
                    .default_effort
                    .clone()
                    .filter(|default| self._native_effort() != Some(default.as_str()));
                return Some(spec.default_effort.clone());
            }
            None
        } else {
            self._pending_effort = None;
            Some(None)
        }
    }

    fn _mode(&self) -> &'static str {
        match (
            self._snapshot
                .pointer("/sandbox/type")
                .and_then(Value::as_str),
            self._snapshot.get("approvalPolicy").and_then(Value::as_str)
        ) {
            (Some("readOnly"), Some("on-request")) => "read-only",
            (Some("workspaceWrite"), Some("on-request")) => "workspace-write",
            (Some("dangerFullAccess"), Some("never")) => "danger-full-access",
            _ => "custom"
        }
    }

    fn _requested_sandbox(&self) -> Option<Value> {
        self._pending_mode.as_deref().map(|mode| match mode {
            "read-only" => json!({"type":"readOnly", "networkAccess":false}),
            "danger-full-access" => json!({"type":"dangerFullAccess"}),
            _ if self._snapshot["sandbox"]["type"] == "workspaceWrite" => {
                self._snapshot["sandbox"].clone()
            }
            _ => json!({"type":"workspaceWrite", "writableRoots":[], "networkAccess":false, "excludeSlashTmp":false,"excludeTmpdirEnvVar":false})
        })
    }
}

/// Cohesive pending configuration intent gathered while a Codex turn is in flight.
#[derive(Clone, Default)]
pub(super) struct MidTurnOverrides {
    model: Option<String>,
    effort: Option<String>,
    mode: Option<String>
}

impl MidTurnOverrides {
    pub(super) fn apply_command(
        &mut self,
        base: &CodexSettings,
        command: crate::session::SessionCommand
    ) -> Result<CodexSettings, String> {
        match command {
            crate::session::SessionCommand::SetConfig { config, value } if config == "model" => {
                let mut clone = base.clone();
                // Stage the target model first so cross-model effort validation checks the new catalog.
                clone
                    .stage(Some(&value), None, self.mode.as_deref())
                    .map_err(|error| error.to_string())?;
                if let Some(explicit_effort) = self.effort.as_deref() {
                    if clone.stage(None, Some(explicit_effort), None).is_err()
                        && let Some(clamped) =
                            clone._clamp_effort_for_model(&value, Some(explicit_effort))
                    {
                        self.effort = clamped;
                    }
                } else {
                    let base_active = base._effective_effort();
                    if let Some(clamped) =
                        clone._clamp_effort_for_model(&value, base_active.as_deref())
                    {
                        self.effort = clamped;
                    }
                }
                self.model = Some(value);
                Ok(clone)
            }
            crate::session::SessionCommand::SetConfig { config, value } if config == "effort" => {
                let mut clone = base.clone();
                clone
                    .stage(self.model.as_deref(), Some(&value), self.mode.as_deref())
                    .map_err(|error| error.to_string())?;
                self.effort = Some(value);
                Ok(clone)
            }
            crate::session::SessionCommand::SetMode { mode } => {
                let mut clone = base.clone();
                clone
                    .stage(self.model.as_deref(), self.effort.as_deref(), Some(&mode))
                    .map_err(|error| error.to_string())?;
                self.mode = Some(mode);
                Ok(clone)
            }
            _ => Err("Configuration choice is unavailable.".into())
        }
    }

    /// Drop or clamp stale mid-turn overrides when a native snapshot moves underneath them.
    pub(super) fn reconcile(&mut self, settings: &CodexSettings) {
        if let Some(model) = self.model.as_deref()
            && settings.clone().stage(Some(model), None, None).is_err()
        {
            self.model = None;
        }
        if let Some(effort) = self.effort.as_deref() {
            let mut probe = settings.clone();
            if let Some(model) = self.model.as_deref() {
                let _ = probe.stage(Some(model), None, None);
            }
            if probe.stage(None, Some(effort), None).is_err() {
                self.effort = self
                    .model
                    .as_deref()
                    .and_then(|model| probe._clamp_effort_for_model(model, Some(effort)))
                    .flatten();
            }
        }
        if let Some(mode) = self.mode.as_deref()
            && settings.clone().stage(None, None, Some(mode)).is_err()
        {
            self.mode = None;
        }
    }

    pub(super) fn apply_to(&self, settings: &mut CodexSettings) -> io::Result<()> {
        let mut first_error = None;
        if let Some(model) = self.model.as_deref()
            && let Err(error) = settings.stage(Some(model), None, None)
        {
            first_error = Some(error);
        }
        if let Some(effort) = self.effort.as_deref()
            && let Err(error) = settings.stage(None, Some(effort), None)
            && first_error.is_none()
        {
            first_error = Some(error);
        }
        if let Some(mode) = self.mode.as_deref()
            && let Err(error) = settings.stage(None, None, Some(mode))
            && first_error.is_none()
        {
            first_error = Some(error);
        }
        match first_error {
            Some(error) => Err(error),
            None => Ok(())
        }
    }

    pub(super) fn commit(
        self,
        settings: &mut CodexSettings,
        session_id: &str,
        events: &impl Fn(crate::session::SessionEvent) -> io::Result<()>
    ) -> io::Result<()> {
        if self.model.is_none() && self.effort.is_none() && self.mode.is_none() {
            return Ok(());
        }
        match self.apply_to(settings) {
            Ok(()) => super::updates::publish(events, settings.event(session_id)?),
            Err(error) => {
                super::updates::publish(
                    events,
                    crate::session::SessionEvent::Failed {
                        operation: "configure",
                        error: error.to_string()
                    }
                )?;
                super::updates::publish(events, settings.event(session_id)?)
            }
        }
    }
}

#[cfg(test)]
#[path = "../../tests/codex/CodexSettings.rs"]
mod tests;
