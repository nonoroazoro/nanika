use super::ChatModes;
use nanika_extension_chat::{ProviderMode, ProviderModes};
use nanika_protocol::{ActionInvocation, View, ViewEvent};

#[test]
fn native_mode_list_uses_shared_layout_and_revokes_stale_choices() {
    let mut modes = ChatModes::default();
    modes.replace(Some(_state()));
    let provider = nanika_extension_chat::Provider::Codex;
    let view = modes.publication(provider);
    view.validate().unwrap();
    let View::List { list } = view else { panic!() };
    let readonly = list.sections[0].items[0].id.clone();
    let workspace = list.sections[0].items[1].id.clone();
    assert_eq!(
        modes.event(_select(workspace), provider).unwrap(),
        Some("workspace-write".into())
    );
    assert_eq!(
        modes.event(_select(readonly.clone()), provider).unwrap(),
        Some("read-only".into())
    );
    modes
        .event(
            ViewEvent::SearchChanged {
                text: "Read".into(),
                minimum_items: 1.try_into().unwrap()
            },
            provider
        )
        .unwrap();
    assert!(modes.event(_select(readonly), provider).is_err());
    let View::List { list } = modes.publication(nanika_extension_chat::Provider::Codex) else {
        panic!()
    };
    assert_eq!(list.total(), 1);
}

#[test]
fn invalid_native_mode_collections_are_not_selectable() {
    for state in [
        ProviderModes::new("unknown", vec![ProviderMode::new("read-only", "Read-only")]),
        ProviderModes::new(
            "same",
            vec![
                ProviderMode::new("same", "One"),
                ProviderMode::new("same", "Two"),
            ]
        ),
        ProviderModes::new(
            "read-only",
            vec![ProviderMode::new("read-only", "Bad\0name")]
        )
    ] {
        let mut modes = ChatModes::default();
        modes.replace(Some(state));
        assert!(modes.state.is_none());
        modes
            .publication(nanika_extension_chat::Provider::Codex)
            .validate()
            .unwrap();
    }
}

fn _state() -> ProviderModes {
    ProviderModes::new(
        "workspace-write",
        vec![
            ProviderMode::new("read-only", "Read-only"),
            ProviderMode::new("workspace-write", "Workspace access"),
        ]
    )
}

fn _select(id: String) -> ViewEvent {
    ViewEvent::ActionInvoked {
        item_id: Some(id),
        action_id: "select-mode".into(),
        invocation: ActionInvocation::Explicit
    }
}
