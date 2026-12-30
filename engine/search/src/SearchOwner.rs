use std::collections::{HashMap, HashSet};
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use crate::constants::SEARCH_QUEUE_CAPACITY;
use crate::{
    Candidate, CandidateCatalog, PendingSearchQuery, SearchCommand, SearchEngine, SearchHandle,
    SearchNotifier, SearchQueueError, SearchSnapshot, UsageKey, UsageMap
};

/// Named owner thread for aggregation, stale-generation rejection, and ranking.
pub struct SearchOwner {
    handle: SearchHandle,
    thread: Option<JoinHandle<()>>
}

impl SearchOwner {
    pub fn spawn(initial_usage: UsageMap) -> std::io::Result<Self> {
        let next_generation = Arc::new(AtomicU64::new(0));
        let (commands, receiver) = mpsc::sync_channel(SEARCH_QUEUE_CAPACITY);
        let pending_query = Arc::new(Mutex::new(None));
        let latest = Arc::new(Mutex::new(None));
        let notifier = Arc::new(Mutex::new(None));
        let mut coordinator = SearchCoordinator::new(
            initial_usage,
            Arc::clone(&latest),
            Arc::clone(&notifier),
            Arc::clone(&next_generation)
        );
        let owner_pending_query = Arc::clone(&pending_query);
        let thread = std::thread::Builder::new()
            .name("nanika-search-owner".to_owned())
            .spawn(move || {
                while let Ok(command) = receiver.recv() {
                    if let Some(next_query) = _take_pending_query(&owner_pending_query) {
                        coordinator.begin_pending_query(next_query);
                    }
                    if coordinator.apply(command).is_break() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            handle: SearchHandle {
                commands,
                pending_query,
                latest,
                next_generation,
                notifier
            },
            thread: Some(thread)
        })
    }

    pub fn handle(&self) -> SearchHandle {
        self.handle.clone()
    }

    pub fn shutdown(mut self) {
        self._stop();
    }

    fn _stop(&mut self) {
        if self.thread.is_none() {
            return;
        }
        if self.handle.commands.send(SearchCommand::Shutdown).is_err() {
            tracing::error!("search owner closed before shutdown was requested");
        }
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::error!("search owner thread panicked");
        }
    }
}

impl Drop for SearchOwner {
    fn drop(&mut self) {
        self._stop();
    }
}

struct SearchCoordinator {
    engine: SearchEngine,
    generation: u64,
    query: String,
    extension_results: HashMap<String, CandidateCatalog>,
    manifests: HashMap<String, CandidateCatalog>,
    static_catalog: HashMap<String, CandidateCatalog>,
    expected_extensions: HashSet<String>,
    instances: Arc<HashMap<String, u64>>,
    usage: UsageMap,
    latest: Arc<Mutex<Option<Arc<SearchSnapshot>>>>,
    notifier: SearchNotifier,
    next_generation: Arc<AtomicU64>
}

impl SearchCoordinator {
    fn new(
        usage: UsageMap,
        latest: Arc<Mutex<Option<Arc<SearchSnapshot>>>>,
        notifier: SearchNotifier,
        next_generation: Arc<AtomicU64>
    ) -> Self {
        Self {
            engine: SearchEngine::new(),
            generation: 0,
            query: String::new(),
            extension_results: HashMap::new(),
            manifests: HashMap::new(),
            static_catalog: HashMap::new(),
            expected_extensions: HashSet::new(),
            instances: Arc::new(HashMap::new()),
            usage,
            latest,
            notifier,
            next_generation
        }
    }

    fn begin_pending_query(&mut self, next_query: PendingSearchQuery) {
        self.generation = next_query.generation;
        self.query = next_query.query;
        self.expected_extensions = next_query.expected_extensions;
        self.extension_results.clear();
        self.expected_extensions
            .retain(|id| !self.static_catalog.contains_key(id));
        self._publish_current();
    }

    fn apply(&mut self, command: SearchCommand) -> ControlFlow<()> {
        match command {
            SearchCommand::WakeQuery => {}
            SearchCommand::RegisterExtension {
                extension_id,
                instance_id,
                completion
            } => self._register_extension(extension_id, instance_id, completion),
            SearchCommand::ExtensionQueryPending {
                generation,
                extension_id,
                instance_id,
                pending
            } => self._set_query_pending(generation, extension_id, instance_id, pending),
            SearchCommand::RemoveExtension {
                extension_id,
                instance_id,
                completion
            } => self._remove_extension(extension_id, instance_id, completion),
            SearchCommand::ReplaceManifest {
                extension_id,
                instance_id,
                candidates
            } => {
                if self._is_active(&extension_id, instance_id) {
                    let catalog = CandidateCatalog::new(&extension_id, candidates);
                    self.manifests.insert(extension_id, catalog);
                    if self.generation != 0 {
                        self._publish_current();
                    }
                }
            }
            SearchCommand::RegisterStaticCatalog {
                extension_id,
                instance_id,
                candidates
            } => self._register_static_catalog(extension_id, instance_id, candidates),
            SearchCommand::CatalogCommit {
                extension_id,
                instance_id,
                replace,
                candidates,
                removed,
                completion
            } => self._commit_catalog(
                extension_id,
                instance_id,
                replace,
                candidates,
                removed,
                completion
            ),
            SearchCommand::ExtensionSnapshot {
                complete,
                generation,
                extension_id,
                instance_id,
                candidates
            } => self._apply_extension_snapshot(
                generation,
                extension_id,
                instance_id,
                candidates,
                complete
            ),
            SearchCommand::ExtensionDelta {
                complete,
                generation,
                extension_id,
                instance_id,
                candidates,
                removed
            } => self._apply_extension_delta(
                generation,
                extension_id,
                instance_id,
                candidates,
                removed,
                complete
            ),
            SearchCommand::ApplyPersistedExecution { key, executed_at } => {
                self._apply_persisted_execution(key, executed_at);
            }
            SearchCommand::ResetPersistedUsage => self._reset_persisted_usage(),
            SearchCommand::Shutdown => return ControlFlow::Break(())
        }
        ControlFlow::Continue(())
    }

    fn _is_active(&self, extension_id: &str, instance_id: u64) -> bool {
        self.instances.get(extension_id) == Some(&instance_id)
    }

    fn _set_pending(&mut self, extension_id: &str, complete: bool) -> bool {
        if complete {
            self.expected_extensions.remove(extension_id)
        } else {
            self.expected_extensions.insert(extension_id.to_owned())
        }
    }

    fn _register_extension(
        &mut self,
        extension_id: String,
        instance_id: u64,
        completion: SyncSender<Result<(), SearchQueueError>>
    ) {
        let result = match Arc::make_mut(&mut self.instances).entry(extension_id) {
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(instance_id);
                Ok(())
            }
            std::collections::hash_map::Entry::Occupied(_) => {
                Err(SearchQueueError::AlreadyRegistered)
            }
        };
        let _ = completion.send(result);
    }

    fn _set_query_pending(
        &mut self,
        generation: u64,
        extension_id: String,
        instance_id: u64,
        pending: bool
    ) {
        if generation != self.generation || !self._is_active(&extension_id, instance_id) {
            return;
        }
        if self._set_pending(&extension_id, !pending) {
            self._publish_progress();
        }
    }

    fn _remove_extension(
        &mut self,
        extension_id: String,
        instance_id: u64,
        completion: SyncSender<()>
    ) {
        if !self._is_active(&extension_id, instance_id) {
            let _ = completion.send(());
            return;
        }
        Arc::make_mut(&mut self.instances).remove(&extension_id);
        self.manifests.remove(&extension_id);
        self.static_catalog.remove(&extension_id);
        self.extension_results.remove(&extension_id);
        self.expected_extensions.remove(&extension_id);
        if self.generation != 0 {
            self._publish_current();
        }
        let _ = completion.send(());
    }

    fn _register_static_catalog(
        &mut self,
        extension_id: String,
        instance_id: u64,
        candidates: Vec<Candidate>
    ) {
        if !self._is_active(&extension_id, instance_id) {
            return;
        }
        let catalog = CandidateCatalog::new(&extension_id, candidates);
        self.static_catalog.insert(extension_id.clone(), catalog);
        self.expected_extensions.remove(&extension_id);
        if self.generation != 0 {
            self._publish_current();
        }
    }

    fn _commit_catalog(
        &mut self,
        extension_id: String,
        instance_id: u64,
        replace: bool,
        candidates: Vec<Candidate>,
        removed: Vec<String>,
        completion: SyncSender<Result<(), SearchQueueError>>
    ) {
        if !self._is_active(&extension_id, instance_id) {
            let _ = completion.send(Err(SearchQueueError::Retired));
            return;
        }
        let changed = replace || !candidates.is_empty() || !removed.is_empty();
        let result = if let Some(catalog) = self.static_catalog.get_mut(&extension_id) {
            if replace {
                *catalog = CandidateCatalog::default();
            }
            catalog.update(&extension_id, candidates, removed);
            Ok(())
        } else {
            Err(SearchQueueError::CatalogUnavailable)
        };
        let applied = result.is_ok();
        let _ = completion.send(result);
        if applied && changed && self.generation != 0 {
            self._publish_current();
        }
    }

    fn _apply_extension_snapshot(
        &mut self,
        generation: u64,
        extension_id: String,
        instance_id: u64,
        candidates: Vec<Candidate>,
        complete: bool
    ) {
        if generation != self.generation || !self._is_active(&extension_id, instance_id) {
            return;
        }
        self._set_pending(&extension_id, complete);
        let catalog = CandidateCatalog::new(&extension_id, candidates);
        let results_changed = self.extension_results.get(&extension_id).map_or_else(
            || catalog.iter().next().is_some(),
            |previous| previous != &catalog
        );
        self.extension_results.insert(extension_id, catalog);
        if results_changed {
            self._publish_current();
        } else {
            self._publish_progress();
        }
    }

    fn _apply_extension_delta(
        &mut self,
        generation: u64,
        extension_id: String,
        instance_id: u64,
        candidates: Vec<Candidate>,
        removed: Vec<String>,
        complete: bool
    ) {
        if generation != self.generation || !self._is_active(&extension_id, instance_id) {
            return;
        }
        // A patch cannot establish a generation's baseline or revive a removed extension.
        if !self.extension_results.contains_key(&extension_id) {
            return;
        }
        let pending_changed = self._set_pending(&extension_id, complete);
        if candidates.is_empty() && removed.is_empty() {
            if pending_changed {
                self._publish_progress();
            }
            return;
        }
        if let Some(catalog) = self.extension_results.get_mut(&extension_id) {
            catalog.update(&extension_id, candidates, removed);
        }
        self._publish_current();
    }

    fn _apply_persisted_execution(&mut self, key: UsageKey, executed_at: u64) {
        let stat = self.usage.entry(key).or_default();
        stat.execution_count = stat.execution_count.saturating_add(1);
        stat.last_executed_at = executed_at;
        if self.generation != 0 {
            self._publish_current();
        }
    }

    fn _reset_persisted_usage(&mut self) {
        self.usage.clear();
        if self.generation != 0 {
            self._publish_current();
        }
    }

    fn _publish_current(&mut self) {
        let generation = self.generation;
        let next_generation = &self.next_generation;
        let candidates = self
            .extension_results
            .values()
            .chain(self.static_catalog.values())
            .chain(self.manifests.values())
            .flat_map(|entries| entries.iter());
        let Some(snapshot) = self.engine.rank(
            generation,
            &self.query,
            candidates,
            &self.usage,
            _unix_timestamp(),
            || next_generation.load(Ordering::Relaxed) > generation
        ) else {
            return;
        };
        self._publish_snapshot(snapshot);
    }

    fn _publish_progress(&mut self) {
        if self.next_generation.load(Ordering::Relaxed) > self.generation {
            return;
        }
        let current = self
            .latest
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        if let Some(current) = current.filter(|snapshot| snapshot.generation == self.generation) {
            self._publish_snapshot((*current).clone());
        }
    }

    fn _publish_snapshot(&mut self, mut snapshot: SearchSnapshot) {
        snapshot.instances = Arc::clone(&self.instances);
        snapshot.pending_extensions = self.expected_extensions.iter().cloned().collect();
        snapshot.pending_extensions.sort();
        let previous = self
            .latest
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        // This owner is the sole writer. Compare outside the lock so readers never
        // wait for a full result-set comparison.
        snapshot.result_revision = match previous.as_ref() {
            Some(previous) => {
                if previous.results == snapshot.results {
                    // Identical rerankings reuse the delivered payload and comparison below.
                    snapshot.results = Arc::clone(&previous.results);
                }
                let same_instances = Arc::ptr_eq(&previous.instances, &snapshot.instances);
                let same_authority = previous.generation == snapshot.generation
                    && ((Arc::ptr_eq(&previous.results, &snapshot.results) && same_instances)
                        || (previous.results.len() == snapshot.results.len()
                            && previous.results.iter().zip(snapshot.results.iter()).all(
                                |(a, b)| {
                                    a.candidate.same_execution_target(&b.candidate)
                                        && (same_instances
                                            || previous.instances.get(a.candidate.extension_id())
                                                == snapshot
                                                    .instances
                                                    .get(b.candidate.extension_id()))
                                }
                            )));
                if same_authority {
                    previous.result_revision
                } else {
                    previous.result_revision + 1
                }
            }
            None => 1
        };
        *self
            .latest
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(Arc::new(snapshot));
        let notify = self
            .notifier
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        if let Some(notify) = notify {
            notify();
        }
    }
}

fn _take_pending_query(
    pending_query: &Mutex<Option<PendingSearchQuery>>
) -> Option<PendingSearchQuery> {
    pending_query
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .take()
}

fn _unix_timestamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}
