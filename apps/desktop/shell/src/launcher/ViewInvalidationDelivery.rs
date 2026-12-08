use std::sync::mpsc::{Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};

use nanika_host::{OperationError, OperationErrorCode as Code};

use super::{
    DesktopRuntime, ExtensionViewSnapshot, SearchDelivery, SearchSession, TextInvalidationNotice,
    TextReadSignal
};

pub(crate) enum ViewInvalidationDelivery {
    Wake,
    Shutdown
}

/// Refreshes extension-owned views independently from Root Search delivery.
/// Extension completion may block, so this worker must never own the search Channel.
pub(crate) fn run_delivery(
    shared: &Mutex<DesktopRuntime>,
    wakes: Receiver<ViewInvalidationDelivery>,
    search_wakes: &SyncSender<SearchDelivery>,
    text_signal: Option<&TextReadSignal>
) {
    while let Ok(event) = wakes.recv() {
        if matches!(event, ViewInvalidationDelivery::Shutdown) {
            break;
        }
        refresh_invalidated_views(shared, search_wakes, text_signal);
        if matches!(
            search_wakes.try_send(SearchDelivery::Wake),
            Err(TrySendError::Disconnected(_))
        ) {
            break;
        }
    }
}

/// Applies text invalidations under the runtime lock and notifies blocked text readers.
pub(super) fn revoke_session_texts(
    shared: &Mutex<DesktopRuntime>,
    text_signal: Option<&TextReadSignal>,
    invalidations: &[nanika_host::RuntimeViewInvalidation]
) {
    let mut revoked_any = false;
    {
        let mut state = shared.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(session) = state.session.as_mut() {
            for invalidation in invalidations {
                if !invalidation.text.is_empty() {
                    if session.navigation.revoke_text(
                        &invalidation.extension_id,
                        invalidation.instance_id,
                        &invalidation.text
                    ) {
                        revoked_any = true;
                    }
                    let notice = session
                        .text_invalidations
                        .entry((invalidation.extension_id.clone(), invalidation.instance_id))
                        .or_insert_with(|| TextInvalidationNotice {
                            extension_id: invalidation.extension_id.clone(),
                            instance_id: invalidation.instance_id,
                            text: Default::default()
                        });
                    notice.text.merge(invalidation.text.clone());
                }
            }
        }
    }
    if revoked_any && let Some(signal) = text_signal {
        signal.notify();
    }
}

fn refresh_invalidated_views(
    shared: &Mutex<DesktopRuntime>,
    search_wakes: &SyncSender<SearchDelivery>,
    text_signal: Option<&TextReadSignal>
) {
    let invalidations = {
        let state = shared.lock().unwrap_or_else(|error| error.into_inner());
        state
            .runtime
            .as_ref()
            .map_or_else(Vec::new, |runtime| runtime.take_view_invalidations())
    };
    // Revoke cached resources before waiting for a potentially slow view refresh.
    revoke_session_texts(shared, text_signal, &invalidations);
    let _ = search_wakes.try_send(SearchDelivery::Wake);
    for invalidation in invalidations {
        let Some((session_id, operation_lock)) = ({
            let state = shared.lock().unwrap_or_else(|error| error.into_inner());
            state
                .session
                .as_ref()
                .map(|session| (session.id, Arc::clone(&session.view_operation_lock)))
        }) else {
            continue;
        };
        let _operation_guard = operation_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let Some((runtime, route, revocation_seq)) = ({
            let state = shared.lock().unwrap_or_else(|error| error.into_inner());
            state.runtime.as_ref().and_then(|runtime| {
                state
                    .session
                    .as_ref()
                    .filter(|session| session.id == session_id)
                    .and_then(|session| {
                        let route = session.navigation.stack.last().filter(|route| {
                            route.instance_id == invalidation.instance_id
                                && route.extension_id == invalidation.extension_id
                        })?;
                        let revocation_seq = session.navigation.text_revocation_seq(route.route_id);
                        Some((Arc::clone(runtime), route.snapshot.clone(), revocation_seq))
                    })
            })
        }) else {
            continue;
        };
        let result = refresh_route(shared, &runtime, &route);
        let completion = match result {
            Ok(completion) => completion,
            Err(error) => {
                tracing::warn!(extension_id = invalidation.extension_id, view_id = route.view_id,
                    %error, "extension view invalidation failed");
                let mut state = shared.lock().unwrap_or_else(|error| error.into_inner());
                runtime.with_extension_instance(&route.extension_id, route.instance_id, || {
                    apply_failure(&mut state, session_id, &route, error);
                });
                continue;
            }
        };
        let mut state = shared.lock().unwrap_or_else(|error| error.into_inner());
        let changed = runtime
            .with_extension_instance(&route.extension_id, route.instance_id, || {
                apply_completion(
                    &mut state,
                    session_id,
                    &route,
                    completion.revision,
                    completion.view,
                    revocation_seq
                )
            })
            .unwrap_or(false);
        drop(state);
        if changed && let Some(signal) = text_signal {
            signal.notify();
        }
    }
}

pub(crate) fn apply_completion(
    state: &mut DesktopRuntime,
    session_id: u64,
    route: &ExtensionViewSnapshot,
    revision: u64,
    view: Option<nanika_protocol::View>,
    revocation_seq: Option<u64>
) -> bool {
    let Some(session) = _current_session(state, session_id, route) else {
        return false;
    };
    session.navigation.finish_refresh(
        route.route_id,
        Ok(view.map(|view| (revision, view))),
        revocation_seq
    )
}

pub(crate) fn apply_failure(
    state: &mut DesktopRuntime,
    session_id: u64,
    route: &ExtensionViewSnapshot,
    error: OperationError
) {
    if let Some(session) = _current_session(state, session_id, route) {
        session
            .navigation
            .finish_refresh(route.route_id, Err(error), None);
    }
}

pub(crate) fn refresh_route(
    shared: &Mutex<DesktopRuntime>,
    runtime: &nanika_host::RuntimeService,
    route: &ExtensionViewSnapshot
) -> Result<nanika_host::RuntimeViewCompletion, OperationError> {
    let result = runtime
        .view_event(
            &route.extension_id,
            route.instance_id,
            route.generation,
            &route.view_id,
            route.revision,
            nanika_protocol::ViewEvent::Invalidated
        )
        .and_then(|completion| {
            completion.recv().map_err(|_| {
                OperationError::with_detail(
                    Code::ViewOperationUnconfirmed,
                    "Extension closed without an invalidated view result."
                )
            })?
        });
    result.and_then(|completion| {
        let already_owned = if let nanika_protocol::NavigationEffect::Push { view_id, .. } =
            &completion.effect
        {
            shared
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .session
                .as_ref()
                .is_some_and(|session| {
                    session.navigation.stack.iter().any(|current| {
                        current.extension_id == route.extension_id && current.view_id == *view_id
                    })
                })
        } else {
            false
        };
        _accept_refresh_effect(&completion.effect, already_owned, |view_id, revision| {
            close_runtime_view(
                runtime,
                &route.extension_id,
                route.instance_id,
                route.generation,
                view_id,
                revision
            )
        })?;
        Ok(completion)
    })
}

pub(crate) fn close_runtime_view(
    runtime: &nanika_host::RuntimeService,
    extension_id: &str,
    instance_id: u64,
    generation: u64,
    view_id: &str,
    revision: u64
) -> Result<(), OperationError> {
    if runtime.instance_id(extension_id) != Some(instance_id) {
        return Ok(());
    }
    runtime
        .close_view(extension_id, instance_id, generation, view_id, revision)?
        .recv()
        .map_err(|_| {
            OperationError::with_detail(
                Code::ViewOperationUnconfirmed,
                "Extension closed without acknowledging view closure."
            )
        })??;
    Ok(())
}

fn _current_session<'a>(
    state: &'a mut DesktopRuntime,
    session_id: u64,
    route: &ExtensionViewSnapshot
) -> Option<&'a mut SearchSession> {
    state.session.as_mut().filter(|session| {
        session.id == session_id
            && session.navigation.stack.last().is_some_and(|current| {
                current.instance_id == route.instance_id
                    && current.route_id == route.route_id
                    && current.revision == route.revision
                    && current.extension_id == route.extension_id
                    && current.view_id == route.view_id
            })
    })
}

fn _accept_refresh_effect(
    effect: &nanika_protocol::NavigationEffect,
    already_owned: bool,
    close: impl FnOnce(&str, u64) -> Result<(), OperationError>
) -> Result<(), OperationError> {
    if *effect == nanika_protocol::NavigationEffect::None {
        return Ok(());
    }
    let primary = OperationError::with_detail(
        Code::ExtensionProtocol,
        "A background view refresh returned a navigation effect."
    );
    // A rejected publication must not leak its new view or close an existing route.
    if !already_owned
        && let nanika_protocol::NavigationEffect::Push {
            view_id, revision, ..
        } = effect
    {
        close(view_id, *revision).map_err(|cleanup| {
            super::NavigationPlan::wrap_cleanup_error(Some(primary.clone()), cleanup)
        })?;
    }
    Err(primary)
}

#[cfg(test)]
#[path = "../../tests/launcher/ViewInvalidationDelivery.rs"]
mod tests;
