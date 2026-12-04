use super::{CodexConnection, updates};
use futures_lite::io::{AsyncRead, AsyncWrite};
use nanika_extension_chat::{ProviderModes, ProviderSelect};
use nanika_protocol::{ViewMetadata, message};
use serde_json::{Value, json};
use std::{io, path::PathBuf};

/// An acknowledged native snapshot. Catalog choices never replace effective settings.
#[derive(Clone)]
pub(super) struct CodexSettings {
    _snapshot: Value,
    _models: Vec<(String, String)>,
    _pending_model: Option<String>,
    _pending_mode: Option<String>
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
            "sandbox"
        ] {
            retained.insert(
                key.into(),
                snapshot.get(key).cloned().unwrap_or(Value::Null)
            );
        }
        retained.insert("thread".into(), json!({"id":updates::identifier(snapshot.get("thread").ok_or_else(||io::Error::other("Native settings have no thread."))?,"id")?}));
        // Thread previews and transcript metadata are not configuration state.
        let snapshot = Value::Object(retained);
        if !directory.is_absolute() || serde_json::to_vec(&snapshot)?.len() > 65_536 {
            return Err(io::Error::other("Invalid native settings snapshot."));
        }
        let settings = Self {
            _snapshot: snapshot,
            _models: Vec::new(),
            _pending_model: None,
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

    pub(super) fn config(&self) -> io::Result<ProviderSelect> {
        let current = self
            ._pending_model
            .as_deref()
            .unwrap_or(updates::identifier(&self._snapshot, "model")?);
        let mut models = self._models.clone();
        let native = updates::identifier(&self._snapshot, "model")?;
        if !models.iter().any(|(model, _)| model == native) {
            models.insert(0, (native.into(), native.into()));
        }
        // The bounded picker includes the current custom model even when absent from the catalog.
        models.truncate(128);
        Ok(ProviderSelect {
            id: "model".into(),
            current_value: current.into(),
            options: models
                .into_iter()
                .map(|(value, name)| crate::ProviderChoice { value, name })
                .collect()
        })
    }

    pub(super) fn modes(&self) -> io::Result<ProviderModes> {
        let current = self._pending_mode.as_deref().unwrap_or(self._mode());
        let mut modes = vec![
            crate::ProviderMode::new("read-only", "Read-only").description("Read files; request approval for actions outside the sandbox."),
            crate::ProviderMode::new("workspace-write", "Workspace").description("Write in the workspace and configured writable roots; request approval for broader access."),
            crate::ProviderMode::new("danger-full-access", "Full access").description("No filesystem or network sandbox. Commands run without approval.")
        ];
        if self._mode() == "custom" {
            modes.insert(
                0,
                crate::ProviderMode::new("custom", "CLI configuration")
                    .description("The current native policy, including custom restrictions.")
            );
        }
        Ok(ProviderModes::new(current, modes))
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
            Some("untrusted") => "policy-approval-untrusted",
            Some("on-request") => "policy-approval-request",
            Some("never") => "policy-approval-never",
            None if approval.get("granular").is_some_and(Value::is_object) => {
                "policy-approval-custom"
            }
            _ => return Err(io::Error::other("Unknown native approval policy."))
        };
        let entries = vec![
            ("context-sandbox", message(sandbox_label, [])),
            ("context-approval", message(approval_label, [])),
        ];
        Ok(entries
            .into_iter()
            .map(|(title, value)| ViewMetadata {
                copyable: None,
                title: message(title, []),
                value: value.into()
            })
            .collect())
    }

    pub(super) fn pending(&self) -> bool {
        self._pending_model.is_some() || self._pending_mode.is_some()
    }

    /// Selection is intent for the next admitted prompt, not a claim of native mutation.
    /// Codex does not persist an empty thread, so reloading it to change options is invalid.
    pub(super) fn stage(&mut self, model: Option<&str>, mode: Option<&str>) -> io::Result<()> {
        if let Some(model) = model {
            if !self._models.iter().any(|(choice, _)| choice == model)
                && self._snapshot["model"] != model
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Native model choice expired."
                ));
            }
            self._pending_model = (self._snapshot["model"] != model).then(|| model.into());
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
    /// policy, including custom roots, managed profiles, reviewer and reasoning effort.
    pub(super) fn turn_params(&self, thread: &str, text: crate::ProviderPrompt) -> Value {
        let mut params = json!({"threadId":thread,"input":super::prompt::input(&text)});
        if let Some(model) = &self._pending_model {
            params["model"] = json!(model);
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
        next._pending_model = self
            ._pending_model
            .clone()
            .filter(|model| next._snapshot["model"] != *model);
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
        next._models = self._models.clone();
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
            config: Some(self.config()?),
            modes: self.modes()?,
            metadata: self.metadata()?,
            pending: self.pending()
        })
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
            _ if self._snapshot["sandbox"]["type"] == "workspaceWrite" => self._snapshot["sandbox"].clone(),
            _ => json!({"type":"workspaceWrite", "writableRoots":[], "networkAccess":false, "excludeSlashTmp":false,"excludeTmpdirEnvVar":false})
        })
    }
}

#[cfg(test)]
#[path = "../../tests/codex/CodexSettings.rs"]
mod tests;
