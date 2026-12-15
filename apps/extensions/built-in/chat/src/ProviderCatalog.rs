use std::io;
use std::path::Path;

use nanika_extension_chat::{ChatConfig, Provider, ProviderDetection, ProviderInstallation};
use nanika_platform::ResolvedExecutable;
use nanika_protocol::{View, ViewEvent, ViewMetadata};

use crate::provider_view::ProviderView;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum _ScanState {
    #[default]
    Idle,
    Requested,
    Starting,
    Running(u64)
}

/// Owns provider discovery state, executable admission, and the provider inventory view.
#[derive(Default)]
pub(crate) struct ProviderCatalog {
    _view: ProviderView,
    _dirty: bool,
    _from_conversation: bool,
    _root_open: bool,
    _scan_state: _ScanState,
    _scan_filtered: bool
}

impl ProviderCatalog {
    pub(crate) fn is_dirty(&self) -> bool {
        self._dirty
    }

    pub(crate) fn is_open(&self) -> bool {
        self._view.open
    }

    pub(crate) fn is_from_conversation(&self) -> bool {
        self._from_conversation
    }

    pub(crate) fn clear_from_conversation(&mut self) {
        self._from_conversation = false;
    }

    pub(crate) fn is_root_open(&self) -> bool {
        self._root_open
    }

    pub(crate) fn discovery_pending(&self) -> bool {
        self._view.scanning || self.scan_pending()
    }

    pub(crate) fn route_open(&self, view_id: &str) -> bool {
        match view_id {
            "providers" => self._root_open,
            "provider-switch" => self._from_conversation,
            _ => false
        }
    }

    pub(crate) fn open_root(&mut self) {
        self._view.open = true;
        self._root_open = true;
        self.begin_scan();
    }

    pub(crate) fn open_switcher(&mut self) {
        self._view.open = true;
        self._from_conversation = true;
        self.begin_scan();
    }

    pub(crate) fn close_route(&mut self, view_id: &str) {
        if view_id == "providers" {
            self._root_open = false;
        } else {
            self._from_conversation = false;
        }
        self._view.open = self._root_open || self._from_conversation;
    }

    pub(crate) fn revision(&self) -> u64 {
        self._view.revision
    }

    pub(crate) fn publication(&self) -> View {
        self._view.publication()
    }

    pub(crate) fn read(
        &self,
        read: &nanika_protocol::TextRead
    ) -> Option<nanika_protocol::TextChunk> {
        self._view.read(read)
    }

    pub(crate) fn advance(&mut self) {
        self._view.revision = self
            ._view
            .revision
            .checked_add(1)
            .expect("provider revision exhausted");
    }

    pub(crate) fn scan_pending(&self) -> bool {
        !matches!(self._scan_state, _ScanState::Idle)
    }

    pub(crate) fn begin_scan(&mut self) {
        self._scan_state = _ScanState::Requested;
        self._view.scanning = true;
        self._view.failure = false;
        self._replace_collection();
        self.advance();
    }

    pub(crate) fn request_background_scan(&mut self) {
        if matches!(self._scan_state, _ScanState::Idle) {
            self._scan_state = _ScanState::Requested;
        }
    }

    pub(crate) fn on_configuration_changed(
        &mut self,
        discovery_affected: bool,
        needs_background_scan: bool
    ) {
        if discovery_affected {
            self._view.installations.clear();
            self._dirty = true;
            let should_scan = self._view.open || needs_background_scan;
            self._scan_state = if should_scan {
                _ScanState::Requested
            } else {
                _ScanState::Idle
            };
            self._view.scanning = should_scan;
            self._replace_collection();
            self.advance();
        } else if needs_background_scan {
            self._scan_state = _ScanState::Requested;
            self._view.scanning = true;
            self._replace_collection();
            self.advance();
        }
    }

    pub(crate) fn on_discovery_started(&mut self, ticket: u64) {
        if matches!(
            self._scan_state,
            _ScanState::Requested | _ScanState::Starting
        ) {
            self._scan_state = _ScanState::Running(ticket);
        }
    }

    pub(crate) fn on_discovered(
        &mut self,
        ticket: u64,
        result: io::Result<Vec<ProviderInstallation>>
    ) -> bool {
        if self._scan_state != _ScanState::Running(ticket) {
            return false;
        }
        self._scan_state = _ScanState::Idle;
        self._view.scanning = false;
        self._view.failure = result.is_err();
        if let Ok(installations) = result {
            if self._scan_filtered {
                for updated in installations {
                    if let Some(existing) = self
                        ._view
                        .installations
                        .iter_mut()
                        .find(|entry| entry.provider == updated.provider)
                    {
                        *existing = updated;
                    } else {
                        self._view.installations.push(updated);
                    }
                }
                self._dirty = true;
            } else {
                self._view.installations = installations;
                self._dirty = false;
            }
        }
        self._scan_filtered = false;
        self._replace_collection();
        self.advance();
        true
    }

    pub(crate) fn take_discovery_request(
        &mut self,
        configuration: Option<&ChatConfig>,
        entry_connecting: bool,
        active_provider: Option<Provider>
    ) -> Option<ChatConfig> {
        if !matches!(self._scan_state, _ScanState::Requested) {
            return None;
        }
        let Some(mut configuration) = configuration.cloned() else {
            self._scan_state = _ScanState::Idle;
            return None;
        };
        self._scan_state = _ScanState::Starting;
        self._scan_filtered = entry_connecting && !self._view.open && active_provider.is_some();
        if self._scan_filtered
            && let Some(active_provider) = active_provider
        {
            // Opening the remembered provider must never probe unrelated CLIs.
            configuration
                .providers
                .retain(|settings| settings.provider == active_provider);
        }
        Some(configuration)
    }

    pub(crate) fn is_configured_and_admitted(
        &self,
        configuration: Option<&ChatConfig>,
        provider: Provider
    ) -> bool {
        configuration.is_some_and(|config| {
            config
                .providers
                .iter()
                .any(|item| item.provider == provider && item.enabled)
        })
    }

    pub(crate) fn admitted_executable(
        &self,
        configuration: Option<&ChatConfig>,
        provider: Provider
    ) -> Option<ResolvedExecutable> {
        if !self.is_configured_and_admitted(configuration, provider) {
            return None;
        }
        self._view
            .installations
            .iter()
            .find(|item| {
                item.provider == provider
                    && matches!(item.detection, ProviderDetection::Detected { .. })
            })
            .and_then(|item| item.executable.clone())
    }

    pub(crate) fn matches_installed_executable(
        &self,
        provider: Provider,
        canonical_path: &Path
    ) -> bool {
        self._view.installations.iter().any(|installation| {
            installation.provider == provider
                && installation
                    .executable
                    .as_ref()
                    .is_some_and(|executable| executable.candidate.canonical_path == canonical_path)
        })
    }

    pub(crate) fn sync_session_context(
        &mut self,
        provider: Option<Provider>,
        context: Vec<ViewMetadata>
    ) -> bool {
        if context != self._view.session_context || provider != self._view.session_provider {
            self._view.session_provider = provider;
            self._view.session_context = context;
            self.advance();
            true
        } else {
            false
        }
    }

    pub(crate) fn handle_event(&mut self, event: ViewEvent) -> bool {
        let View::List { list } = self._view.publication() else {
            return false;
        };
        match event {
            ViewEvent::Invalidated | ViewEvent::Resumed => true,
            ViewEvent::SearchChanged { text, .. }
                if nanika_protocol::validate_view_search_text(&text).is_ok() =>
            {
                self._view.query = text;
                self._replace_collection();
                true
            }
            ViewEvent::SelectionChanged {
                collection_id,
                index
            } if collection_id == list.collection_id => {
                let Some(item) = list.sections[0].items.get(index) else {
                    return false;
                };
                self._view.selected = Some(item.id.clone());
                true
            }
            ViewEvent::ListRangeChanged {
                collection_id,
                offset,
                count
            } => {
                collection_id == list.collection_id
                    && (offset < list.total() || (offset == 0 && list.total() == 0))
                    && count.get() > 0
            }
            _ => false
        }
    }

    fn _replace_collection(&mut self) {
        self._view.collection = self
            ._view
            .collection
            .checked_add(1)
            .expect("provider collection exhausted");
    }
}
