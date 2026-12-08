use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use super::{
    DesktopRuntime, RootSearchSnapshot, SearchPhase, SearchResult, TextInvalidationNotice,
    TextReadSignal
};

pub(crate) enum SearchDelivery {
    Wake,
    Shutdown
}

/// The sole Root Search Channel writer. Core callbacks only wake it, so transport never blocks
/// a search or extension owner. The next update waits for the WebView acknowledgement.
pub(crate) fn run_delivery(
    shared: &Mutex<DesktopRuntime>,
    wakes: Receiver<SearchDelivery>,
    text_signal: Option<&TextReadSignal>
) {
    run_delivery_with_preparation(shared, wakes, text_signal, |runtime, snapshot| {
        runtime.prepare_visible_entries(snapshot, snapshot.results.len());
    });
}

pub(crate) fn run_delivery_with_preparation(
    shared: &Mutex<DesktopRuntime>,
    wakes: Receiver<SearchDelivery>,
    text_signal: Option<&TextReadSignal>,
    prepare: impl Fn(&nanika_host::RuntimeService, &nanika_search::SearchSnapshot)
) {
    while let Ok(event) = wakes.recv() {
        if matches!(event, SearchDelivery::Shutdown) {
            break;
        }
        let (routes_changed, pending) = {
            let mut state = shared.lock().unwrap_or_else(|error| error.into_inner());
            _prepare_delivery(&mut state)
        };
        if routes_changed && let Some(signal) = text_signal {
            signal.notify();
        }
        let Some((
            latest,
            range_changed,
            offset,
            end,
            mut update,
            updates,
            runtime,
            session_id,
            revision,
            phase
        )) = pending
        else {
            continue;
        };
        // Preparation completion wakes delivery too. Only a changed search
        // snapshot schedules preparation, never navigation or acknowledgements.
        if range_changed && let (Some(runtime), Some(snapshot)) = (&runtime, &latest) {
            prepare(
                runtime,
                &nanika_search::SearchSnapshot {
                    generation: snapshot.generation,
                    result_revision: snapshot.result_revision,
                    instances: Arc::clone(&snapshot.instances),
                    normalized_query: snapshot.normalized_query.clone(),
                    pending_extensions: snapshot.pending_extensions.clone(),
                    results: snapshot.results[offset..end].into()
                }
            );
        }
        if range_changed {
            update.results = Some(latest.as_ref().map_or_else(Vec::new, |snapshot| {
                snapshot.results[offset..end]
                    .iter()
                    .map(|ranked| {
                        let mut result = SearchResult::from_candidate(
                            &ranked.candidate,
                            runtime.as_ref().and_then(|runtime| {
                                runtime.extension_icon(ranked.candidate.extension_id())
                            })
                        );
                        result.instance_id = snapshot
                            .instances
                            .get(ranked.candidate.extension_id())
                            .copied()
                            .unwrap_or(0);
                        result.resource_scope = runtime.as_ref().and_then(|runtime| {
                            runtime.localization_scope(ranked.candidate.extension_id())
                        });
                        result
                    })
                    .collect()
            }));
        }
        let count = update.results.as_ref().map(Vec::len);
        match updates.send(update) {
            Ok(()) => {
                tracing::debug!(
                    session_id,
                    revision,
                    ?phase,
                    results = ?count,
                    "search update queued for WebView"
                );
            }
            Err(error) => {
                tracing::error!(session_id, revision, %error, "search Channel send failed");
                let mut state = shared.lock().unwrap_or_else(|error| error.into_inner());
                let updated = if let Some(session) = state
                    .session
                    .as_mut()
                    .filter(|session| session.id == session_id)
                {
                    session.transport_error =
                        Some("Search updates could not be sent. Reload the window.".to_owned());
                    true
                } else {
                    false
                };
                drop(state);
                if updated && let Some(signal) = text_signal {
                    signal.notify();
                }
            }
        }
    }
}

type _PreparedDelivery = (
    Option<Arc<nanika_search::SearchSnapshot>>,
    bool,
    usize,
    usize,
    RootSearchSnapshot,
    tauri::ipc::Channel<RootSearchSnapshot>,
    Option<Arc<nanika_host::RuntimeService>>,
    u64,
    u64,
    SearchPhase
);

fn _prepare_delivery(state: &mut DesktopRuntime) -> (bool, Option<_PreparedDelivery>) {
    let active = state
        .runtime
        .as_ref()
        .map(|runtime| runtime.extension_info());
    let mut routes_changed = false;
    if let (Some(infos), Some(session)) = (active, state.session.as_mut()) {
        session.text_instances.retain(|id, instance| {
            let live = infos
                .iter()
                .any(|info| info.id == *id && info.enabled && info.instance_id == Some(*instance));
            if !live {
                session.text_invalidations.insert(
                    (id.clone(), *instance),
                    TextInvalidationNotice {
                        extension_id: id.clone(),
                        instance_id: *instance,
                        text: nanika_protocol::TextInvalidation { documents: None }
                    }
                );
            }
            live
        });
        for route in &session.navigation.stack {
            if infos.iter().any(|info| {
                info.id == route.extension_id
                    && info.enabled
                    && info.instance_id == Some(route.instance_id)
            }) {
                session
                    .text_instances
                    .insert(route.extension_id.clone(), route.instance_id);
            }
        }
        // Other extensions still own their views. Removing a lower route must
        // not silently discard an active extension's resources above it.
        routes_changed = session.navigation.retain_live_routes(|route| {
            infos.iter().any(|info| {
                info.id == route.extension_id
                    && info.enabled
                    && info.instance_id == Some(route.instance_id)
            })
        });
    }
    let DesktopRuntime {
        runtime,
        session,
        startup_error,
        localization
    } = state;
    let Some(session) = session else {
        return (routes_changed, None);
    };
    if session.transport_error.is_some() {
        return (routes_changed, None);
    }
    let latest = runtime
        .as_ref()
        .and_then(|runtime| runtime.latest_snapshot())
        .filter(|snapshot| snapshot.generation == session.generation);
    if session.in_flight.is_some() {
        return (routes_changed, None);
    }
    let phase = if startup_error.is_some() {
        SearchPhase::Error
    } else if latest.is_some() {
        SearchPhase::Ready
    } else {
        SearchPhase::Searching
    };
    let error = startup_error.as_ref().map(|failure| failure.error.clone());
    let warnings = runtime
        .as_ref()
        .map_or_else(Vec::new, |runtime| runtime.search_warnings());
    let unchanged = session.phase == Some(phase)
        && session.error == error
        && session.warnings == warnings
        && match (&latest, &session.delivered) {
            (Some(next), Some(previous)) => Arc::ptr_eq(next, previous),
            (None, None) => true,
            _ => false
        };
    if unchanged
        && session.delivered_localization_revision == localization.revision
        && session.text_invalidations.is_empty()
        && session.delivered_range == Some(session.result_range)
        && session.delivered_navigation_revision == session.navigation.revision
    {
        return (routes_changed, None);
    }
    let results_changed = session.phase.is_none()
        || match (&latest, &session.delivered) {
            (Some(next), Some(previous)) => {
                next.authority() != previous.authority()
                    || !Arc::ptr_eq(&next.results, &previous.results)
            }
            (None, None) => false,
            _ => true
        };
    if results_changed {
        session.result_revision = latest
            .as_ref()
            .map_or(0, |snapshot| snapshot.result_revision);
    }
    let range_changed = results_changed || session.delivered_range != Some(session.result_range);
    let total_results = latest.as_ref().map_or(0, |snapshot| snapshot.results.len());
    let offset = session.result_range.0.min(total_results.saturating_sub(1));
    let end = offset
        .saturating_add(session.result_range.1)
        .min(total_results);
    let route = session
        .navigation
        .stack
        .last()
        .map(|route| (route.route_id, route.revision));
    let mut navigation = session.navigation.snapshot();
    if session.revision != 0 && route == session.delivered_route {
        navigation.current = None;
    }
    session.revision += 1;
    let update = RootSearchSnapshot {
        text_invalidations: session
            .text_invalidations
            .drain()
            .map(|(_, notice)| notice)
            .collect(),
        navigation,
        session_id: session.id,
        localization: (session.delivered_localization_revision != localization.revision)
            .then_some(*localization),
        request_id: session.request_id,
        revision: session.revision,
        query: session.query.clone(),
        results: None,
        result_revision: session.result_revision,
        result_offset: offset,
        total_results,
        phase,
        error: error.clone(),
        warnings: warnings.clone(),
        pending_extensions: latest
            .as_ref()
            .map_or_else(Vec::new, |snapshot| snapshot.pending_extensions.clone())
    };
    let updates = session.updates.clone();
    let runtime = runtime.clone();
    // Reserve before unlocking: a synchronous callback can acknowledge during
    // send. No result conversion, view serialization or IPC owns shared state.
    session.in_flight = Some((session.revision, Instant::now()));
    session.phase = Some(phase);
    session.error = error;
    session.warnings = warnings;
    session.delivered = latest.clone();
    session.delivered_range = Some(session.result_range);
    session.delivered_navigation_revision = session.navigation.revision;
    session.delivered_localization_revision = localization.revision;
    session.delivered_route = route;
    let session_id = session.id;
    let revision = session.revision;
    (
        routes_changed,
        Some((
            latest,
            range_changed,
            offset,
            end,
            update,
            updates,
            runtime,
            session_id,
            revision,
            phase
        ))
    )
}
