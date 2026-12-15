use super::codex_settings::{CodexSettings, MidTurnOverrides};
use crate::session::SessionLocator;

/// Selection and settings share one worker owner; drafts and persistence stay in the domain.
pub(super) struct CodexSession {
    pub locator: SessionLocator,
    pub settings: CodexSettings,
    pub pending_prompts: crate::PendingPromptQueue
}

impl CodexSession {
    /// Route session notifications identically while idle or awaiting a control reply.
    pub(super) fn notify(
        &mut self,
        method: &str,
        params: &serde_json::Value,
        overrides: Option<&mut MidTurnOverrides>,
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
                        let apply_result = match overrides {
                            Some(pending) => {
                                pending.reconcile(&self.settings);
                                pending.apply_to(&mut display)
                            }
                            None => Ok(())
                        };
                        let event = match apply_result {
                            Ok(()) => display.event(&self.locator.session_id)?,
                            Err(error) => {
                                super::updates::publish(
                                    events,
                                    crate::session::SessionEvent::Failed {
                                        operation: "configure",
                                        error: error.to_string()
                                    }
                                )?;
                                self.settings.event(&self.locator.session_id)?
                            }
                        };
                        super::updates::publish(events, event)?;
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
        let (model, effort, mode) = match &command {
            crate::session::SessionCommand::SetConfig { config, value } if config == "model" => {
                (Some(value.as_str()), None, None)
            }
            crate::session::SessionCommand::SetConfig { config, value } if config == "effort" => {
                (None, Some(value.as_str()), None)
            }
            crate::session::SessionCommand::SetMode { mode } => (None, None, Some(mode.as_str())),
            _ => (Some(""), None, None)
        };
        match self.settings.stage(model, effort, mode) {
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
