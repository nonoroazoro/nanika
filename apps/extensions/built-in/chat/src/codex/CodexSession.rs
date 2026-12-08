use super::codex_settings::CodexSettings;
use crate::session::SessionLocator;

/// Selection and settings share one worker owner; drafts and persistence stay in the domain.
pub(super) struct CodexSession {
    pub locator: SessionLocator,
    pub settings: CodexSettings
}

impl CodexSession {
    /// Route session notifications identically while idle or awaiting a control reply.
    pub(super) fn notify(
        &mut self,
        method: &str,
        params: &serde_json::Value,
        next_model: Option<&str>,
        next_mode: Option<&str>,
        events: &impl Fn(crate::session::SessionEvent) -> std::io::Result<()>
    ) -> std::io::Result<()> {
        if params.get("threadId").and_then(serde_json::Value::as_str)
            != Some(self.locator.session_id.as_str())
        {
            return Ok(());
        }
        match method {
            "thread/settings/updated" => {
                match params
                    .get("threadSettings")
                    .ok_or_else(|| {
                        std::io::Error::other("Native settings notification is incomplete.")
                    })
                    .and_then(|value| self.settings.notification(&self.locator.session_id, value))
                {
                    Ok(settings) => {
                        self.settings = settings;
                        let mut display = self.settings.clone();
                        if let Err(error) = display.stage(next_model, next_mode) {
                            super::updates::publish(
                                events,
                                crate::session::SessionEvent::Failed {
                                    operation: "configure",
                                    error: error.to_string()
                                }
                            )?;
                        }
                        super::updates::publish(
                            events,
                            self.settings.event(&self.locator.session_id)?
                        )?;
                    }
                    Err(error) => super::updates::publish(
                        events,
                        crate::session::SessionEvent::Failed {
                            operation: "configure",
                            error: error.to_string()
                        }
                    )?
                }
            }
            "thread/name/updated" => {
                if let Some(name) = params.get("threadName").and_then(serde_json::Value::as_str) {
                    super::updates::title(events, &self.locator.session_id, name)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Stage next-message intent locally. Native turn/start owns the actual mutation.
    pub(super) fn reconfigure(
        &mut self,
        events: &impl Fn(crate::session::SessionEvent) -> std::io::Result<()>,
        command: crate::session::SessionCommand
    ) -> std::io::Result<()> {
        let (model, mode) = match &command {
            crate::session::SessionCommand::SetModel { config, value } if config == "model" => {
                (Some(value.as_str()), None)
            }
            crate::session::SessionCommand::SetMode { mode } => (None, Some(mode.as_str())),
            _ => (Some(""), None)
        };
        match self.settings.stage(model, mode) {
            Ok(()) => {
                super::updates::publish(events, self.settings.event(&self.locator.session_id)?)
            }
            Err(error) => super::updates::publish(
                events,
                crate::session::SessionEvent::Failed {
                    operation: "configure",
                    error: error.to_string()
                }
            )
        }
    }
}
