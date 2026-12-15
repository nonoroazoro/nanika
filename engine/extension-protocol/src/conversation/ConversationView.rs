use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::{
    Action, ConversationOperation, ConversationPermission, ConversationTextInput, LocalizedText
};

pub const MAX_CONVERSATION_PERMISSIONS: usize = 8;
pub const MAX_COMPOSER_CHARS: u32 = 32_768;
pub const MAX_CONVERSATION_TITLE_CHARS: u32 = 256;
pub const MAX_SETUP_RECENT_ITEMS: usize = 3;

/// A bounded publication, not a second conversation store. The binding changes on session switch,
/// while message document revisions may change independently during streaming.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConversationView {
    pub binding: String,
    pub title: LocalizedText,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub icon: Option<crate::ViewItemIcon>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub setup: Option<crate::ViewSetup>,
    /// Short, ordered context kept visible while full metadata is disclosed on demand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub summary: Option<Vec<crate::ViewMetadata>>,
    pub metadata: Vec<crate::ViewMetadata>,
    #[serde(default)]
    pub working: bool,
    /// A visible connection/restore state, separate from an accepted assistant turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub loading: Option<LocalizedText>,
    pub transcript: crate::TranscriptSource,
    #[serde(default)]
    pub selects: Vec<crate::ConversationSelect>,
    pub composer: ConversationTextInput,
    pub rename: Option<ConversationTextInput>,
    pub actions: Vec<Action>,
    /// Explains why disabled actions are unavailable; input controls use their declared action.
    pub disabled_reason: Option<LocalizedText>,
    pub operation: Option<ConversationOperation>,
    pub permissions: Vec<ConversationPermission>
}

impl ConversationView {
    pub fn validate(&self) -> Result<(), String> {
        crate::view::validate_id("conversation binding", &self.binding)?;
        if let Some(icon) = &self.icon {
            icon.validate("conversation icon")?;
        }
        self.transcript.validate()?;
        if self.metadata.len() > 8 {
            return Err("conversation has too much metadata".into());
        }
        for entry in &self.metadata {
            entry.value.validate()?;
        }
        if let Some(summary) = &self.summary {
            if summary.len() > 3 {
                return Err("conversation summary has too many entries".into());
            }
            for entry in summary {
                entry.value.validate()?;
            }
        }
        crate::validate_actions(&self.actions)?;
        let mut stop_actions = self
            .actions
            .iter()
            .filter(|action| action.role == Some(crate::ActionRole::Stop));
        if let Some(stop) = stop_actions.next() {
            if stop_actions.next().is_some() {
                return Err("conversation declares multiple stop actions".into());
            }
            if stop.id == self.composer.action_id
                || self
                    .rename
                    .as_ref()
                    .is_some_and(|input| stop.id == input.action_id)
            {
                return Err("stop action cannot share a text input action".into());
            }
        }
        if let Some(setup) = &self.setup {
            if setup.secondary_action_ids.len() > 4 {
                return Err("conversation setup has too many secondary actions".into());
            }
            if setup.recent_loading.is_some() && setup.recent_section.is_some() {
                return Err(
                    "conversation setup recent loading cannot coexist with recent items".into()
                );
            }
            if let Some(recent) = &setup.recent_section
                && (recent.items.is_empty() || recent.items.len() > MAX_SETUP_RECENT_ITEMS)
            {
                return Err("conversation setup recent section must contain 1 to 3 items".into());
            }
            let recent_ids = setup
                .recent_section
                .iter()
                .flat_map(|section| section.items.iter().map(|item| &item.action_id));
            let mut ids = HashSet::new();
            for id in std::iter::once(&setup.primary_action_id)
                .chain(&setup.secondary_action_ids)
                .chain(recent_ids)
            {
                if !ids.insert(id) {
                    return Err("conversation setup actions must be unique".into());
                }
                // Setup actions have no text payload, including alternate entry paths.
                if *id == self.composer.action_id
                    || self
                        .rename
                        .as_ref()
                        .is_some_and(|input| *id == input.action_id)
                {
                    return Err("conversation setup cannot use a text input action".into());
                }
                if !self
                    .actions
                    .iter()
                    .any(|action| action.id == *id && action.enabled)
                {
                    return Err("conversation setup requires enabled actions".into());
                }
            }
        }
        if self
            .actions
            .iter()
            .any(|action| action.id == self.composer.action_id && !action.enabled)
            && self.disabled_reason.is_none()
        {
            return Err("disabled conversation composer requires a reason".into());
        }
        self.composer.validate(MAX_COMPOSER_CHARS, &self.actions)?;
        if let Some(ConversationOperation {
            state: crate::ConversationOperationState::Replaced { previous_binding },
            ..
        }) = &self.operation
        {
            crate::view::validate_id("previous conversation binding", previous_binding)?;
            if previous_binding == &self.binding {
                return Err("replaced conversation must use a new binding".into());
            }
        }
        if let Some(rename) = &self.rename {
            rename.validate(MAX_CONVERSATION_TITLE_CHARS, &self.actions)?;
            if rename.id == self.composer.id || rename.action_id == self.composer.action_id {
                return Err("composer and rename must use distinct controls and actions".into());
            }
        }
        if self.selects.len() > 8 {
            return Err("conversation has too many selects".into());
        }
        let mut controls = HashSet::from([self.composer.id.as_str()]);
        if let Some(rename) = &self.rename {
            controls.insert(rename.id.as_str());
        }
        let mut summary_slots = HashSet::new();
        for select in &self.selects {
            if let Some(index) = select.summary_index
                && (usize::from(index) >= self.summary.as_ref().map_or(0, Vec::len)
                    || !summary_slots.insert(index))
            {
                return Err("conversation select summary position is invalid".into());
            }
            crate::view::validate_id("conversation select", &select.id)?;
            if let Some(group) = &select.group {
                crate::view::validate_id("conversation select group", group)?;
            }
            if select.presentation == Some(crate::ConversationSelectPresentation::Toggle)
                && select.options.len() != 2
            {
                return Err("toggle conversation select requires exactly two options".into());
            }
            let mut values = HashSet::new();
            if !controls.insert(&select.id)
                || select.options.is_empty()
                || select.options.len() > 128
                || !select
                    .options
                    .iter()
                    .any(|option| option.value == select.selected_value)
            {
                return Err("conversation select is invalid".into());
            }
            for option in &select.options {
                crate::view::validate_id("conversation option", &option.value)?;
                if !values.insert(&option.value) {
                    return Err("conversation options must be unique".into());
                }
            }
        }
        self._validate_permissions()?;
        self.visit_texts(&mut |field, text, maximum, allow_empty| {
            text.validate_literals(|value| {
                crate::view::validate_text(field, value, maximum, allow_empty)
            })
        })
    }

    /// Localization admission also visits descriptions and controls outside the message viewport.
    pub fn visit_texts<'a>(
        &'a self,
        visitor: &mut impl FnMut(&str, &'a LocalizedText, usize, bool) -> Result<(), String>
    ) -> Result<(), String> {
        visitor(
            "conversation title",
            &self.title,
            MAX_CONVERSATION_TITLE_CHARS as usize,
            false
        )?;
        for entry in self.summary.iter().flatten() {
            visitor("conversation summary title", &entry.title, 128, false)?;
            if let crate::ViewMetadataValue::Text(value) = &entry.value {
                visitor("conversation summary value", value, 512, false)?;
            }
        }
        if let Some(loading) = &self.loading {
            visitor("conversation loading", loading, 256, false)?;
        }
        if let Some(setup) = &self.setup {
            visitor("conversation setup title", &setup.title, 256, false)?;
            if let Some(recent_loading) = &setup.recent_loading {
                visitor(
                    "conversation setup recent loading",
                    recent_loading,
                    128,
                    false
                )?;
            }
            if let Some(recent) = &setup.recent_section {
                visitor("conversation setup recent title", &recent.title, 128, false)?;
                for item in &recent.items {
                    visitor(
                        "conversation setup recent item title",
                        &item.title,
                        MAX_CONVERSATION_TITLE_CHARS as usize,
                        false
                    )?;
                }
            }
        }
        for entry in &self.metadata {
            visitor("conversation metadata title", &entry.title, 128, false)?;
            if let crate::ViewMetadataValue::Text(value) = &entry.value {
                visitor("conversation metadata value", value, 4096, false)?;
            }
        }
        visitor(
            "composer placeholder",
            &self.composer.placeholder,
            256,
            true
        )?;
        for select in &self.selects {
            visitor("conversation select title", &select.title, 128, false)?;
            for option in &select.options {
                visitor("conversation option title", &option.title, 128, false)?;
                if let Some(group) = &option.group {
                    visitor("option group", group, 128, false)?;
                }
            }
        }
        if let Some(rename) = &self.rename {
            visitor("rename placeholder", &rename.placeholder, 256, true)?;
        }
        if let Some(reason) = &self.disabled_reason {
            visitor("conversation disabled reason", reason, 512, false)?;
        }
        if let Some(ConversationOperation {
            state: crate::ConversationOperationState::Failed { message },
            ..
        }) = &self.operation
        {
            visitor(
                "conversation operation failure",
                message,
                crate::MAX_ERROR_MESSAGE_CHARS,
                false
            )?;
        }
        for permission in &self.permissions {
            visitor(
                "conversation permission description",
                &permission.description,
                2_048,
                false
            )?;
            for option in &permission.options {
                visitor("conversation permission option", &option.title, 128, false)?;
            }
        }
        Ok(())
    }

    fn _validate_permissions(&self) -> Result<(), String> {
        if self.permissions.len() > MAX_CONVERSATION_PERMISSIONS {
            return Err("conversation has too many pending permissions".into());
        }
        let mut ids = HashSet::new();
        for permission in &self.permissions {
            permission.validate()?;
            if !ids.insert(&permission.id) {
                return Err("conversation permission ids must be unique".into());
            }
        }
        Ok(())
    }
}
