use super::ChatModels;
use nanika_extension_chat::ProviderSelect;

#[test]
fn model_selection_uses_native_ids_and_allows_reapplying_current_choices() {
    let mut models = ChatModels::default();
    models.replace(Some(&_options()));
    let control = models
        .control(true, nanika_extension_chat::Provider::Codex)
        .unwrap();
    assert_eq!(control.selected_value, "model-a");
    assert_eq!(control.options.len(), 2);
    assert!(models.choose("model-a").is_ok());
    assert!(models.choose("foreign").is_err());
    assert_eq!(
        models.choose("model-b").unwrap(),
        ("native-model".into(), "model-b".into())
    );
    assert!(
        !models
            .control(false, nanika_extension_chat::Provider::Codex)
            .unwrap()
            .enabled
    );
}

#[test]
fn invalid_native_choices_do_not_expose_model_selection() {
    let mut value = serde_json::to_value(_options()).unwrap();
    value["options"][1]["value"] = serde_json::json!("model-a");
    let invalid: ProviderSelect = serde_json::from_value(value).unwrap();
    let mut models = ChatModels::default();
    models.replace(Some(&invalid));
    assert!(
        models
            .control(true, nanika_extension_chat::Provider::Codex)
            .is_none()
    );
}

fn _options() -> ProviderSelect {
    serde_json::from_value(serde_json::json!({
        "id": "native-model", "name": "Model", "category": "model", "type": "select",
        "currentValue": "model-a",
        "options": [
            { "value": "model-a", "name": "Model A" },
            { "value": "model-b", "name": "Model B" }
        ]
    }))
    .unwrap()
}

#[test]
fn major_version_labels_preserve_native_option_order() {
    let options: ProviderSelect = serde_json::from_value(serde_json::json!({
        "id":"model", "name":"Model", "category":"model", "type":"select", "currentValue":"gpt-6-astra",
        "options":[
            {"value":"gpt-6.1-sol","name":"GPT-6.1-Sol"},
            {"value":"gpt-5.6-sol","name":"GPT-5.6-Sol"},
            {"value":"gpt-6-astra","name":"GPT-6-Astra"},
            {"value":"custom","name":"Custom"},
            {"value":"gpt-5.5","name":"GPT-5.5"}
        ]
    })).unwrap();
    let mut models = ChatModels::default();
    models.replace(Some(&options));
    let control = models
        .control(true, nanika_extension_chat::Provider::Codex)
        .unwrap();
    assert_eq!(
        control
            .options
            .iter()
            .map(|option| option.value.as_str())
            .collect::<Vec<_>>(),
        [
            "gpt-6.1-sol",
            "gpt-5.6-sol",
            "gpt-6-astra",
            "custom",
            "gpt-5.5"
        ]
    );
    assert_eq!(
        control
            .options
            .iter()
            .map(|option| option.group.clone())
            .collect::<Vec<_>>(),
        [
            Some("GPT-6".into()),
            Some("GPT-5".into()),
            Some("GPT-6".into()),
            None,
            Some("GPT-5".into())
        ]
    );
}
