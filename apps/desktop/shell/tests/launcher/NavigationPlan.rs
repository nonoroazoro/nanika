use nanika_host::{OperationError, OperationErrorCode as Code, PreferredWindowSize};
use nanika_protocol::{DetailContent, DetailView, NavigationEffect, View};

use super::super::NavigationRoute;
use super::NavigationPlan;
use crate::launcher::{ExtensionViewSnapshot, NavigationState};

fn _detail_view(label: &str) -> View {
    View::Detail {
        detail: DetailView {
            title: None,
            content: DetailContent::Text {
                value: label.into(),
                document: nanika_protocol::TextDocumentIndex::new(label.into(), "r1".into(), label)
                    .unwrap()
                    .document,
                syntax_highlighting: false
            },
            metadata: Vec::new(),
            actions: Vec::new()
        }
    }
}

fn _extension(id: &str) -> nanika_host::RuntimeExtensionInfo {
    nanika_host::RuntimeExtensionInfo {
        preferred_window_size: PreferredWindowSize::Compact,
        resource_scope: None,
        id: id.into(),
        name: "Test".into(),
        name_search_values: vec!["Test".into()],
        configuration_search_values: Default::default(),
        enabled: true,
        pending: false,
        state: nanika_host::RuntimeExtensionState::Ready,
        instance_id: Some(1),
        lifecycle_error: None,
        configuration_error: None,
        icon: "icon.png".into(),
        icon_hash: None
    }
}

fn _route(route_id: u64, ext_id: &str, view_id: &str) -> NavigationRoute {
    NavigationRoute::new(ExtensionViewSnapshot {
        resource_scope: None,
        route_id,
        extension_id: ext_id.into(),
        extension_name: "Test".into(),
        extension_icon_url: "icon.png".into(),
        instance_id: 1,
        generation: 1,
        view_id: view_id.into(),
        revision: 1,
        view: std::sync::Arc::new(_detail_view(view_id))
    })
}

#[test]
fn prepare_pop_and_promote_compute_routes_to_close_and_parent_restoration() {
    let mut nav = NavigationState::default();
    nav.stack.push(_route(1, "ext.a", "root"));
    nav.stack.push(_route(2, "ext.a", "child"));
    nav.stack.push(_route(3, "ext.b", "foreign"));

    let pop = NavigationPlan::prepare(
        &nav,
        ("ext.b", 1),
        1,
        &NavigationEffect::Pop,
        Some(3),
        false
    );
    assert_eq!(pop.routes_to_close.len(), 1);
    assert_eq!(pop.routes_to_close[0].route_id, 3);
    assert!(pop.restore_parent);
    assert!(!pop.dismiss);

    let wrong_owner = NavigationPlan::prepare(
        &nav,
        ("ext.a", 1),
        1,
        &NavigationEffect::Pop,
        Some(2),
        false
    );
    assert!(wrong_owner.routes_to_close.is_empty());
    assert!(!wrong_owner.restore_parent);

    let already_closed =
        NavigationPlan::prepare(&nav, ("ext.b", 1), 1, &NavigationEffect::Pop, Some(3), true);
    assert!(already_closed.routes_to_close.is_empty());
    assert!(already_closed.restore_parent);

    let promote = NavigationPlan::prepare(
        &nav,
        ("ext.a", 1),
        1,
        &NavigationEffect::Promote {
            view_id: "root".into()
        },
        None,
        false
    );
    assert_eq!(promote.routes_to_close.len(), 1);
    assert_eq!(promote.routes_to_close[0].route_id, 2);
    assert!(promote.restore_parent);
}

#[test]
fn rollback_partial_removes_closed_routes_on_failed_commit_or_extension_loss() {
    let mut nav = NavigationState::default();
    let ext = _extension("ext.a");
    nav.stack.push(_route(1, "ext.a", "first"));
    nav.stack.push(_route(2, "ext.a", "second"));

    let duplicate_push = NavigationEffect::Push {
        view_id: "second".into(),
        revision: 1,
        view: Box::new(_detail_view("second"))
    };
    let error =
        NavigationPlan::commit(&mut nav, &ext, 1, 1, duplicate_push, None, &[1]).unwrap_err();
    assert!(matches!(
        error,
        OperationError::Host {
            code: Code::ExtensionProtocol,
            ..
        }
    ));
    assert_eq!(nav.stack.len(), 1);
    assert_eq!(nav.stack[0].route_id, 2);

    let mismatched_pop =
        NavigationPlan::commit(&mut nav, &ext, 1, 1, NavigationEffect::Pop, Some(99), &[])
            .unwrap_err();
    assert!(matches!(
        mismatched_pop,
        OperationError::Host {
            code: Code::ViewChanged,
            ..
        }
    ));
    assert_eq!(nav.stack.len(), 1);
}

#[test]
fn orphan_push_target_identifies_only_newly_created_views() {
    let mut nav = NavigationState::default();
    nav.stack.push(_route(1, "ext.a", "existing"));

    let existing_push = NavigationEffect::Push {
        view_id: "existing".into(),
        revision: 3,
        view: Box::new(_detail_view("existing"))
    };
    assert!(NavigationPlan::orphan_push_target(Some(&nav), "ext.a", 1, &existing_push).is_none());
    assert_eq!(
        NavigationPlan::orphan_push_target(Some(&nav), "ext.a", 2, &existing_push),
        Some(("existing".into(), 3))
    );

    let new_push = NavigationEffect::Push {
        view_id: "fresh".into(),
        revision: 4,
        view: Box::new(_detail_view("fresh"))
    };
    assert_eq!(
        NavigationPlan::orphan_push_target(Some(&nav), "ext.a", 1, &new_push),
        Some(("fresh".into(), 4))
    );
    assert_eq!(
        NavigationPlan::orphan_push_target(None, "ext.a", 1, &new_push),
        Some(("fresh".into(), 4))
    );
}
