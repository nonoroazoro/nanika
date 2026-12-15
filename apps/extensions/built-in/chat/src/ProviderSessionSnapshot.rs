/// Settings returned by a provider when creating or restoring a session.
#[derive(Debug, Default)]
pub struct ProviderSessionSnapshot {
    pub session_id: String,
    pub controls: Vec<crate::ProviderSelect>,
    pub modes: Option<crate::ProviderModes>
}

impl ProviderSessionSnapshot {
    pub fn new(session_id: impl Into<String>) -> Self {
        Self {
            session_id: session_id.into(),
            ..Self::default()
        }
    }

    pub fn controls(mut self, controls: Vec<crate::ProviderSelect>) -> Self {
        self.controls = controls;
        self
    }

    pub fn modes(mut self, modes: crate::ProviderModes) -> Self {
        self.modes = Some(modes);
        self
    }
}
