use nanika_host::{OperationError, OperationErrorCode as Code, RuntimeExtensionInfo};
use nanika_protocol::NavigationEffect;

use super::{ExtensionViewSnapshot, NavigationState};

/// Pure two-phase transaction plan for applying a `NavigationEffect`.
///
/// Separates closing superseded extension views outside shared locks from
/// atomic stack commit/rollback inside the session lock.
pub(crate) struct NavigationPlan {
    pub(crate) routes_to_close: Vec<ExtensionViewSnapshot>,
    pub(crate) restore_parent: bool,
    pub(crate) dismiss: bool
}

impl NavigationPlan {
    pub(crate) fn prepare(
        navigation: &NavigationState,
        origin: (&str, u64),
        generation: u64,
        effect: &NavigationEffect,
        expected_route: Option<u64>,
        already_closed: bool
    ) -> Self {
        let dismiss = matches!(effect, NavigationEffect::Dismiss);
        let (extension_id, instance_id) = origin;
        let (routes_to_close, restore_parent) = match effect {
            NavigationEffect::Pop => {
                let owns_top = navigation.stack.last().is_some_and(|route| {
                    route.extension_id == extension_id
                        && route.instance_id == instance_id
                        && route.generation == generation
                        && expected_route.is_none_or(|id| route.route_id == id)
                });
                if !owns_top {
                    (Vec::new(), false)
                } else {
                    (
                        if already_closed {
                            Vec::new()
                        } else {
                            navigation
                                .stack
                                .last()
                                .map(|route| route.snapshot.clone())
                                .into_iter()
                                .collect()
                        },
                        true
                    )
                }
            }
            NavigationEffect::Promote { view_id } => {
                if let Some(target) = navigation.stack.iter().find(|route| {
                    route.extension_id == extension_id
                        && route.instance_id == instance_id
                        && route.generation == generation
                        && route.view_id == *view_id
                }) {
                    let top_changed = navigation
                        .stack
                        .last()
                        .is_some_and(|top| top.route_id != target.route_id);
                    let closing = navigation
                        .stack
                        .iter()
                        .rev()
                        .filter(|route| {
                            route.extension_id == extension_id
                                && route.instance_id == instance_id
                                && route.route_id != target.route_id
                        })
                        .map(|route| route.snapshot.clone())
                        .collect();
                    (closing, top_changed)
                } else {
                    (Vec::new(), false)
                }
            }
            _ => (Vec::new(), false)
        };
        Self {
            routes_to_close,
            restore_parent,
            dismiss
        }
    }

    pub(crate) fn rollback_partial(navigation: &mut NavigationState, closed_route_ids: &[u64]) {
        if !closed_route_ids.is_empty() {
            navigation.retain_live_routes(|route| !closed_route_ids.contains(&route.route_id));
        }
    }

    /// Identifies a newly pushed view that must be closed if its target session disappears or rejects it.
    pub(crate) fn orphan_push_target(
        navigation: Option<&NavigationState>,
        extension_id: &str,
        instance_id: u64,
        effect: &NavigationEffect
    ) -> Option<(String, u64)> {
        match effect {
            NavigationEffect::Push {
                view_id, revision, ..
            } if !navigation.is_some_and(|nav| {
                nav.stack.iter().any(|route| {
                    route.extension_id == extension_id
                        && route.instance_id == instance_id
                        && route.view_id == *view_id
                })
            }) =>
            {
                Some((view_id.clone(), *revision))
            }
            _ => None
        }
    }

    pub(crate) fn commit(
        navigation: &mut NavigationState,
        extension: &RuntimeExtensionInfo,
        instance_id: u64,
        generation: u64,
        effect: NavigationEffect,
        expected_route: Option<u64>,
        closed_route_ids: &[u64]
    ) -> Result<(), OperationError> {
        let outcome = if matches!(effect, NavigationEffect::Pop)
            && let Some(route_id) = expected_route
            && !navigation
                .stack
                .last()
                .is_some_and(|route| route.route_id == route_id)
        {
            Err(OperationError::with_detail(
                Code::ViewChanged,
                "The extension view changed before navigation committed."
            ))
        } else {
            navigation.apply(extension, instance_id, generation, effect)
        };
        if outcome.is_err() {
            Self::rollback_partial(navigation, closed_route_ids);
        }
        outcome
    }

    pub(crate) fn wrap_cleanup_error(
        primary: Option<OperationError>,
        cleanup: OperationError
    ) -> OperationError {
        OperationError::Cleanup {
            primary: Box::new(
                primary.unwrap_or_else(|| OperationError::new(Code::SessionUnavailable))
            ),
            cleanup: Box::new(cleanup)
        }
    }
}

#[cfg(test)]
#[path = "../../tests/launcher/NavigationPlan.rs"]
mod tests;
