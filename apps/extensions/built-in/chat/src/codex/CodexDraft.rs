use super::{
    CodexConnection, codex_settings::codex_modes, models::CodexModelSpec, session::exchange,
    updates
};
use futures_lite::io::{AsyncRead, AsyncWrite};
use nanika_extension_chat::{ProviderModes, ProviderSelect};
use serde_json::{Value, json};
use std::{io, path::Path};

/// Pre-turn selection is passed to thread/start, never represented by a fabricated thread.
pub(super) struct CodexDraft {
    pub model: String,
    pub effort: Option<String>,
    pub effort_overridden: bool,
    pub mode: String,
    pub mode_overridden: bool,
    _initial_mode: String,
    _models: Vec<CodexModelSpec>
}

impl CodexDraft {
    pub async fn load<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
        connection: &mut CodexConnection<R, W>,
        request: &mut u32,
        directory: &Path
    ) -> io::Result<Self> {
        let config = exchange(
            connection,
            request,
            "config/read",
            json!({"includeLayers": false, "cwd": directory})
        )
        .await?;
        let (mut models, default) = super::models::load(connection, request).await?;
        let raw_config = config.get("config");
        let model = match raw_config.and_then(|config| config.get("model")) {
            Some(Value::String(model)) => {
                updates::identifier(&json!({"model":model}), "model")?.to_owned()
            }
            None | Some(Value::Null) => default.ok_or_else(|| {
                io::Error::other("Codex returned no configured or default model.")
            })?,
            _ => {
                return Err(io::Error::other(
                    "Codex returned an invalid configured model."
                ));
            }
        };
        if !models.iter().any(|spec| spec.id == model) {
            models.truncate(127);
            models.push(CodexModelSpec {
                id: model.clone(),
                name: model.clone(),
                efforts: Vec::new(),
                default_effort: None
            });
        }
        let configured_effort = raw_config
            .and_then(|c| c.get("model_reasoning_effort"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        let effort = models
            .iter()
            .find(|spec| spec.id == model)
            .and_then(|spec| {
                configured_effort
                    .as_deref()
                    .filter(|val| spec.efforts.iter().any(|choice| choice.value == *val))
                    .map(str::to_owned)
                    .or_else(|| spec.default_effort.clone())
            });
        let sandbox_mode = raw_config
            .and_then(|c| c.get("sandbox_mode"))
            .and_then(Value::as_str);
        let approval_policy = raw_config
            .and_then(|c| c.get("approval_policy"))
            .and_then(Value::as_str);
        let mode = match (sandbox_mode, approval_policy) {
            (Some("read-only"), None | Some("on-request")) => "read-only",
            (Some("workspace-write") | None, None | Some("on-request")) => "workspace-write",
            (Some("danger-full-access"), Some("never")) => "danger-full-access",
            _ => "custom"
        }
        .to_owned();

        Ok(Self {
            model,
            effort,
            effort_overridden: false,
            mode: mode.clone(),
            mode_overridden: false,
            _initial_mode: mode,
            _models: models
        })
    }

    pub fn choose(&mut self, config: &str, value: &str) -> io::Result<()> {
        match config {
            "model" => {
                let Some(spec) = self._models.iter().find(|spec| spec.id == value) else {
                    return Err(io::Error::other("Model choice is unavailable"));
                };
                self.model = value.to_owned();
                let still_supported = self
                    .effort
                    .as_deref()
                    .is_some_and(|effort| spec.efforts.iter().any(|choice| choice.value == effort));
                if !still_supported {
                    self.effort = spec.default_effort.clone();
                    self.effort_overridden = self.effort.is_some() && self.effort_overridden;
                }
                Ok(())
            }
            "effort" => {
                let Some(spec) = self
                    ._models
                    .iter()
                    .find(|spec| spec.id == self.model && !spec.efforts.is_empty())
                else {
                    return Err(io::Error::other("Reasoning effort is unavailable"));
                };
                if !spec.efforts.iter().any(|choice| choice.value == value) {
                    return Err(io::Error::other("Reasoning effort choice is unavailable"));
                }
                self.effort = Some(value.to_owned());
                self.effort_overridden = true;
                Ok(())
            }
            _ => Err(io::Error::other("Configuration choice is unavailable"))
        }
    }

    pub fn choose_mode(&mut self, mode: &str) -> io::Result<()> {
        if !matches!(mode, "read-only" | "workspace-write" | "danger-full-access")
            && mode != self._initial_mode
        {
            return Err(io::Error::other("Execution mode is unavailable."));
        }
        if mode != self.mode {
            self.mode = mode.to_owned();
            self.mode_overridden = self.mode != self._initial_mode;
        }
        Ok(())
    }

    pub fn controls(&self) -> io::Result<Vec<ProviderSelect>> {
        Ok(super::models::build_controls(
            &self._models,
            &self.model,
            None,
            self.effort.as_deref()
        ))
    }

    pub fn modes(&self) -> ProviderModes {
        codex_modes(
            &self.mode,
            self._initial_mode == "custom" || self.mode == "custom"
        )
    }
}
