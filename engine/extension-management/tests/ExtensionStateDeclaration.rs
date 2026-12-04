use nanika_extension_package::{InstalledExtension, parse_extension_manifest};
use serde_json::{Value, json};

#[test]
fn state_declaration_survives_admission_and_validates_only_declared_fields() {
    let manifest = parse_extension_manifest(&_manifest().to_string()).unwrap();
    let installed = InstalledExtension::from_manifest(
        manifest,
        "test-program".into(),
        "test-resources".into(),
        false
    )
    .unwrap();
    let declaration = installed.state.unwrap();
    assert!(declaration.validate_value(&json!({})).is_ok());
    assert!(
        declaration
            .validate_value(&json!({"codex": {"nativeSessionId": "native-一"}}))
            .is_ok()
    );
    for value in [
        json!({"transcript": "must not be stored"}),
        json!({"codex": {"nativeSessionId": 12}}),
        json!({"codex": {"nativeSessionId": "x".repeat(129)}}),
        json!({"codex": {"title": "not part of locator"}}),
        json!([])
    ] {
        assert!(declaration.validate_value(&value).is_err());
    }
    let mut small = declaration;
    small.max_bytes = 16;
    assert!(
        small
            .validate_value(&json!({"codex": {"nativeSessionId": "123"}}))
            .is_err()
    );
}

#[test]
fn state_permissions_require_a_declaration_and_read_access() {
    for permissions in [json!([]), json!(["state.write"])] {
        let mut manifest = _manifest();
        manifest["permissions"] = permissions;
        assert!(parse_extension_manifest(&manifest.to_string()).is_err());
    }
    for permissions in [json!(["state.read"]), json!(["state.read", "state.write"])] {
        let mut manifest = _manifest();
        manifest["permissions"] = permissions;
        assert!(parse_extension_manifest(&manifest.to_string()).is_ok());
        manifest.as_object_mut().unwrap().remove("state");
        assert!(parse_extension_manifest(&manifest.to_string()).is_err());
    }
}

#[test]
fn invalid_state_bounds_and_schema_are_rejected_at_admission() {
    parse_extension_manifest(&_manifest().to_string()).unwrap();
    for max_bytes in [0, 1, 65_537] {
        let mut manifest = _manifest();
        manifest["state"]["maxBytes"] = json!(max_bytes);
        assert!(parse_extension_manifest(&manifest.to_string()).is_err());
    }
    for schema in [
        json!({"type": "string"}),
        json!({"type": "object", "properties": {}}),
        json!({"type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]}),
        json!({"type": "object", "properties": {"id": {"type": "string", "maxLength": 4097}}}),
        json!({"type": "object", "properties": {"ids": {"type": "array", "items": {"type": "string"}}}})
    ] {
        let mut manifest = _manifest();
        manifest["state"]["schema"] = schema;
        assert!(parse_extension_manifest(&manifest.to_string()).is_err());
    }
}

fn _manifest() -> Value {
    json!({
        "format": "nanika-extension", "manifestVersion": 1,
        "id": "com.example.state", "name": "State example", "icon": "assets/icon.png",
        "version": "0.1.0", "hostApi": "^0.1",
        "targets": {"aarch64-apple-darwin": {"entrypoint": "bin/aarch64-apple-darwin/example"}},
        "runtime": {"protocol": "nanika", "protocolVersion": 1},
        "permissions": ["state.read", "state.write"],
        "state": {"schemaVersion": 1,"maxBytes": 1024, "schema": {
            "type": "object", "properties": {"codex": {
                "type": "object", "properties": {"nativeSessionId": {"type": "string", "maxLength": 128}},
                "required": ["nativeSessionId"]
            }}
        }}
    })
}

#[test]
fn historical_formats_are_read_only_and_versions_are_bounded() {
    let mut value = _manifest();
    value["state"]["schemaVersion"] = json!(2);
    value["state"]["readableSchemas"] =
        json!({"1":{"type":"object","properties":{"oldId":{"type":"string","maxLength":128}}}});
    let manifest = parse_extension_manifest(&value.to_string()).unwrap();
    let declaration = manifest.state.unwrap();
    assert!(
        declaration
            .validate_read(1, &json!({"oldId":"native"}))
            .is_ok()
    );
    assert!(
        declaration
            .validate_value(&json!({"oldId":"native"}))
            .is_err()
    );
    assert!(declaration.validate_read(3, &json!({})).is_err());
    for version in [0, 1] {
        value["state"]["schemaVersion"] = json!(version);
        assert!(parse_extension_manifest(&value.to_string()).is_err());
    }
}
