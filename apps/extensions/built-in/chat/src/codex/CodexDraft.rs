use super::{CodexConnection, session::exchange, updates};
use futures_lite::io::{AsyncRead, AsyncWrite};
use nanika_extension_chat::ProviderSelect;
use serde_json::json;
use std::{io, path::Path};

/// Pre-turn selection is passed to thread/start, never represented by a fabricated thread.
pub(super) struct CodexDraft {
    pub model: String,
    _models: Vec<(String, String)>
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
        let model = match config.get("config").and_then(|config| config.get("model")) {
            Some(serde_json::Value::String(model)) => {
                updates::identifier(&json!({"model":model}), "model")?.to_owned()
            }
            None | Some(serde_json::Value::Null) => default.ok_or_else(|| {
                io::Error::other("Codex returned no configured or default model.")
            })?,
            _ => {
                return Err(io::Error::other(
                    "Codex returned an invalid configured model."
                ));
            }
        };
        if !models.iter().any(|(id, _)| id == &model) {
            models.truncate(127);
            models.push((model.clone(), model.clone()));
        }
        Ok(Self {
            model,
            _models: models
        })
    }

    pub fn choose(&mut self, model: &str) -> io::Result<()> {
        if !self._models.iter().any(|(id, _)| id == model) {
            return Err(io::Error::other("Model choice is unavailable"));
        }
        self.model = model.to_owned();
        Ok(())
    }

    pub fn config(&self) -> io::Result<ProviderSelect> {
        Ok(ProviderSelect {
            id: "model".into(),
            current_value: self.model.clone(),
            options: self
                ._models
                .iter()
                .map(|(value, name)| crate::ProviderChoice {
                    value: value.clone(),
                    name: name.clone()
                })
                .collect()
        })
    }
}
