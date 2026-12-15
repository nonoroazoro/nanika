use super::ChatControls;
use nanika_extension_chat::{ProviderChoice, ProviderSelect};
use nanika_protocol::ConversationSelectPresentation;

#[test]
fn model_selection_uses_native_ids_and_allows_reapplying_current_choices() {
    let mut controls = ChatControls::default();
    controls.replace(&[_options()]);
    let published = controls.controls(true, nanika_extension_chat::Provider::Codex, false);
    assert_eq!(published.len(), 1);
    let control = &published[0];
    assert_eq!(control.selected_value, "model-a");
    assert_eq!(control.options.len(), 2);
    assert!(controls.choose("model", "model-a").is_ok());
    assert!(controls.choose("model", "foreign").is_err());
    assert_eq!(
        controls.choose("model", "model-b").unwrap(),
        ("model".into(), "model-b".into())
    );
    assert!(!controls.controls(false, nanika_extension_chat::Provider::Codex, false)[0].enabled);
}

#[test]
fn invalid_native_choices_do_not_expose_model_selection() {
    let mut value = serde_json::to_value(_options()).unwrap();
    value["options"][1]["value"] = serde_json::json!("model-a");
    let invalid: ProviderSelect = serde_json::from_value(value).unwrap();
    let mut controls = ChatControls::default();
    controls.replace(&[invalid]);
    assert!(
        controls
            .controls(true, nanika_extension_chat::Provider::Codex, false)
            .is_empty()
    );
}

#[test]
fn multi_control_group_preserves_presentation_effort_and_native_labels() {
    let mut model = _options();
    model.presentation = Some(ConversationSelectPresentation::Select);
    model.group = Some("model".into());

    let mut effort = ProviderSelect::new(
        "effort",
        "high",
        vec![
            ProviderChoice::new("low", "Low"),
            ProviderChoice::new("high", "High"),
        ]
    )
    .title("Effort")
    .presentation(ConversationSelectPresentation::Scale)
    .group("model");

    let mut controls = ChatControls::default();
    controls.replace(&[model, effort.clone()]);
    let published = controls.controls(true, nanika_extension_chat::Provider::Codex, true);
    assert_eq!(published.len(), 2);
    assert_eq!(published[0].summary_index, Some(1));
    assert_eq!(
        published[0].title,
        nanika_protocol::LocalizedText::Literal("Model".into())
    );
    assert_eq!(
        published[0].presentation,
        Some(ConversationSelectPresentation::Select)
    );
    assert_eq!(published[1].id, "effort");
    assert_eq!(
        published[1].title,
        nanika_protocol::LocalizedText::Literal("Effort".into())
    );
    assert_eq!(published[1].summary_index, None);
    assert_eq!(
        published[1].presentation,
        Some(ConversationSelectPresentation::Scale)
    );
    assert_eq!(published[1].group.as_deref(), Some("model"));
    assert_eq!(
        published[1].options[1].title,
        nanika_protocol::LocalizedText::Literal("High".into())
    );
    assert_eq!(
        controls.choose("effort", "low").unwrap(),
        ("effort".into(), "low".into())
    );

    // Toggle presentation enforces exactly two options.
    effort.presentation = Some(ConversationSelectPresentation::Toggle);
    effort.options.push(ProviderChoice::new("max", "Max"));
    controls.replace(&[effort]);
    assert!(
        controls
            .controls(true, nanika_extension_chat::Provider::Codex, false)
            .is_empty()
    );
}

fn _options() -> ProviderSelect {
    serde_json::from_value(serde_json::json!({
        "id": "model", "name": "Model", "category": "model", "type": "select",
        "currentValue": "model-a",
        "options": [
            { "value": "model-a", "name": "Model A" },
            { "value": "model-b", "name": "Model B" }
        ]
    }))
    .unwrap()
}

#[test]
fn rejects_reserved_control_ids_and_invalid_literal_titles() {
    let mut controls = ChatControls::default();
    let reserved: Vec<ProviderSelect> = ["mode", "composer", "rename"]
        .into_iter()
        .map(|id| ProviderSelect::new(id, "a", vec![ProviderChoice::new("a", "A")]))
        .collect();
    controls.replace(&reserved);
    assert!(
        controls
            .controls(true, nanika_extension_chat::Provider::Codex, false)
            .is_empty()
    );

    let bad_title =
        ProviderSelect::new("extra", "a", vec![ProviderChoice::new("a", "A")]).title("   ");
    controls.replace(&[bad_title]);
    assert!(
        controls
            .controls(true, nanika_extension_chat::Provider::Codex, false)
            .is_empty()
    );
}
