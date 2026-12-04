use crate::{ResourceSet, SupportedLocale, validate_action_presentation};
use nanika_protocol::{LocalizedText, NavigationEffect, View};

/// Check pushed views from both action completions and view-event responses.
pub fn validate_navigation_presentation(
    effect: &NavigationEffect,
    resources: Option<&ResourceSet>
) -> Result<(), String> {
    effect.validate()?;
    if let NavigationEffect::Push { view, .. } = effect {
        validate_view_presentation(view, resources)?;
    }
    Ok(())
}

/// Validate a complete package-owned view before replacing the last accepted publication.
pub fn validate_view_presentation(
    view: &View,
    resources: Option<&ResourceSet>
) -> Result<(), String> {
    view.validate()?;
    view.visit_actions(&mut |actions| validate_action_presentation(actions, resources))?;
    view.visit_texts(&mut |field, text, maximum, allow_empty| {
        _validate_text(field, text, maximum, allow_empty, resources)
    })
}

/// Source pages have the same localization authority as their owning view.
pub fn validate_source_presentation(
    source: &nanika_protocol::SourceChunk,
    resources: Option<&ResourceSet>
) -> Result<(), String> {
    if let nanika_protocol::SourceChunk::Transcript { entries, .. } = source {
        for entry in entries {
            for (field, text, maximum) in [
                ("message label", entry.message.label.as_ref(), 256),
                (
                    "message explanation",
                    entry.message.explanation.as_ref(),
                    2048
                ),
                (
                    "activity summary",
                    entry
                        .message
                        .details
                        .as_ref()
                        .and_then(|details| details.summary.as_ref()),
                    1024
                )
            ] {
                if let Some(text) = text {
                    _validate_text(field, text, maximum, false, resources)?;
                }
            }
        }
    }
    Ok(())
}

fn _validate_text(
    field: &str,
    text: &LocalizedText,
    maximum: usize,
    allow_empty: bool,
    resources: Option<&ResourceSet>
) -> Result<(), String> {
    if !matches!(text, LocalizedText::Message(_)) {
        return Ok(());
    }
    let resources = resources
        .ok_or_else(|| format!("{field}: message reference requires localization resources"))?;
    for locale in [SupportedLocale::English, SupportedLocale::SimplifiedChinese] {
        for platform in ["macos", "windows"] {
            resources
                .format(locale, text, platform, maximum, allow_empty)
                .map_err(|error| format!("{field}: {}: {platform}: {error}", locale.as_str()))?;
        }
    }
    Ok(())
}
