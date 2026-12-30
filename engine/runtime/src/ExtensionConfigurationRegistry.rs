use std::collections::{BTreeMap, HashMap};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering}
};

use nanika_config::{CommandPreference, ConfigStore, ExtensionConfigurationFile};
use nanika_extension_package::{
    CommandContribution, ConfigurationContribution, ConfigurationPersistence
};
use nanika_protocol::ExtensionConfiguration;
use serde_json::Value;

use crate::{
    ConfigurationApplication, ConfigurationSaveError, ConfigurationSaveOutcome,
    ExtensionOperationReservation, OperationError, OperationErrorCode as Code,
    RuntimeExtensionCommand, RuntimeExtensionConfiguration
};

/// Owns the reservation across persistence, application, and final reconciliation.
pub(crate) struct ConfigurationOperation {
    pub(crate) _reservation: ExtensionOperationReservation,
    pub(crate) registry: Arc<ExtensionConfigurationRegistry>,
    pub(crate) extension_id: String,
    pub(crate) key: String,
    pub(crate) value: Value,
    pub(crate) persistence: ConfigurationPersistence,
    pub(crate) configuration: ExtensionConfiguration
}

impl ConfigurationOperation {
    pub(crate) fn run(
        self,
        apply: impl FnOnce(
            ExtensionConfiguration,
            bool
        ) -> Result<ConfigurationApplication, OperationError>
    ) -> ConfigurationSaveOutcome {
        let error = self._run(apply).err();
        self.registry.outcome(&self.extension_id, error)
    }

    fn _run(
        &self,
        apply: impl FnOnce(
            ExtensionConfiguration,
            bool
        ) -> Result<ConfigurationApplication, OperationError>
    ) -> Result<(), ConfigurationSaveError> {
        let apply_first = self.persistence == ConfigurationPersistence::AfterApply;
        if !apply_first {
            self.registry
                .persist(&self.extension_id, &self.key, self.value.clone())
                .map_err(|detail| ConfigurationSaveError::SaveFailed { detail })?;
        }
        let applied = apply(self.configuration.clone(), apply_first);
        match applied {
            Ok(ConfigurationApplication::Applied) => {
                self.registry
                    .set_effective(&self.extension_id, Some(self.configuration.clone()));
                if apply_first {
                    // Persistence failure cannot roll back the confirmed effective state.
                    self.registry
                        .persist(&self.extension_id, &self.key, self.value.clone())
                        .map_err(|detail| ConfigurationSaveError::AppliedButNotSaved { detail })?;
                }
                Ok(())
            }
            Ok(ConfigurationApplication::Deferred) if !apply_first => Ok(()),
            Ok(ConfigurationApplication::Deferred) => Err(ConfigurationSaveError::Unavailable),
            Err(cause) => {
                // A rejected request or disconnected process cannot prove its actual state.
                self.registry.set_effective(&self.extension_id, None);
                if apply_first {
                    Err(ConfigurationSaveError::UnconfirmedNotSaved {
                        cause: Box::new(cause)
                    })
                } else {
                    Err(ConfigurationSaveError::SavedButNotApplied {
                        cause: Box::new(cause)
                    })
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
struct RegisteredConfiguration {
    revision: u64,
    contribution: ConfigurationContribution,
    values: BTreeMap<String, Value>,
    effective: Option<BTreeMap<String, Value>>
}

#[derive(Debug, Clone)]
struct RegisteredCommand {
    definition: CommandContribution,
    confirmable: bool,
    search_values: Vec<String>,
    preference: CommandPreference
}

#[derive(Debug, Clone)]
struct RegisteredCommands {
    commands: Vec<RegisteredCommand>
}

impl RegisteredCommands {
    fn snapshot(&self) -> Vec<RuntimeExtensionCommand> {
        self.commands.iter().map(_runtime_command).collect()
    }

    fn preferences(&self) -> BTreeMap<String, CommandPreference> {
        self.commands
            .iter()
            .map(|entry| (entry.definition.command.clone(), entry.preference))
            .collect()
    }

    fn persisted_overrides(&self) -> BTreeMap<String, CommandPreference> {
        self.commands
            .iter()
            .filter(|entry| !entry.preference.is_default(entry.confirmable))
            .map(|entry| (entry.definition.command.clone(), entry.preference))
            .collect()
    }
}

pub(crate) struct ExtensionConfigurationRegistry {
    _revision: AtomicU64,
    store: ConfigStore,
    registered: Mutex<HashMap<String, RegisteredConfiguration>>,
    registered_commands: Mutex<HashMap<String, RegisteredCommands>>,
    pub(crate) operations: Arc<crate::ExtensionOperationGate>
}

impl ExtensionConfigurationRegistry {
    pub(crate) fn new(store: ConfigStore) -> Self {
        Self {
            _revision: AtomicU64::new(0),
            store,
            registered: Mutex::new(HashMap::new()),
            registered_commands: Mutex::new(HashMap::new()),
            operations: Arc::new(crate::ExtensionOperationGate::default())
        }
    }

    pub(crate) fn register_commands(
        &self,
        extension_id: &str,
        commands: &[CommandContribution],
        resources: Option<&nanika_localization::ResourceSet>
    ) {
        if commands.is_empty() {
            return;
        }
        let overrides = self._load_command_overrides(extension_id, commands);
        let platform = nanika_platform::target_platform().as_str();
        let entries = commands
            .iter()
            .map(|definition| {
                let confirmable = definition.action.confirmation_title.is_some();
                let mut preference = overrides
                    .get(&definition.command)
                    .copied()
                    .unwrap_or_default();
                if !confirmable {
                    preference.require_confirmation = None;
                }
                let mut search_values = Vec::new();
                for text in std::iter::once(&definition.title)
                    .chain(definition.keywords.iter())
                    .chain(definition.category.iter())
                {
                    if let Ok(values) = nanika_localization::text_search_values(
                        text,
                        resources,
                        platform,
                        128,
                        |_| Ok(())
                    ) {
                        for value in values {
                            if !search_values.contains(&value) {
                                search_values.push(value);
                            }
                        }
                    }
                }
                RegisteredCommand {
                    definition: definition.clone(),
                    confirmable,
                    search_values,
                    preference
                }
            })
            .collect();
        self.registered_commands
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(
                extension_id.to_owned(),
                RegisteredCommands { commands: entries }
            );
        self._revision.fetch_add(1, Ordering::Release);
    }

    pub(crate) fn command_preferences(
        &self,
        extension_id: &str
    ) -> BTreeMap<String, CommandPreference> {
        self.registered_commands
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(extension_id)
            .map(RegisteredCommands::preferences)
            .unwrap_or_default()
    }

    pub(crate) fn extension_commands(&self) -> HashMap<String, Vec<RuntimeExtensionCommand>> {
        self.registered_commands
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .iter()
            .map(|(extension_id, registered)| (extension_id.clone(), registered.snapshot()))
            .collect()
    }

    /// A snapshot can outlive a policy change while the search owner processes its queue.
    pub(crate) fn authorize_command(
        &self,
        extension_id: &str,
        entry_id: &str,
        invocation: nanika_protocol::ActionInvocation
    ) -> Result<(), OperationError> {
        let registered = self
            .registered_commands
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(entry) = registered.get(extension_id).and_then(|group| {
            group
                .commands
                .iter()
                .find(|entry| entry.definition.command == entry_id)
        }) && (!entry.preference.enabled
            || (entry
                .preference
                .effective_require_confirmation(entry.confirmable)
                && invocation != nanika_protocol::ActionInvocation::Confirmed))
        {
            return Err(OperationError::new(Code::ActionUnavailable));
        }
        Ok(())
    }

    /// Persist a single command visibility or confirmation override while preserving values and comments.
    pub(crate) fn persist_command_preference(
        &self,
        extension_id: &str,
        command_id: &str,
        enabled: Option<bool>,
        require_confirmation: Option<bool>
    ) -> Result<(RuntimeExtensionCommand, BTreeMap<String, CommandPreference>), OperationError>
    {
        if enabled.is_none() && require_confirmation.is_none() {
            return Err(OperationError::new(Code::InvalidConfiguration));
        }
        let (target_confirmable, next_preference, persisted_overrides) = {
            let registered = self
                .registered_commands
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let entry = registered
                .get(extension_id)
                .and_then(|group| {
                    group
                        .commands
                        .iter()
                        .find(|command| command.definition.command == command_id)
                })
                .ok_or_else(|| OperationError::new(Code::InvalidConfiguration))?;
            if require_confirmation.is_some() && !entry.confirmable {
                return Err(OperationError::new(Code::InvalidConfiguration));
            }
            let mut next = entry.preference;
            if let Some(enabled) = enabled {
                next.enabled = enabled;
            }
            if let Some(require_confirmation) = require_confirmation {
                next.require_confirmation = Some(require_confirmation);
            }
            if !entry.confirmable {
                next.require_confirmation = None;
            }
            let mut overrides = registered
                .get(extension_id)
                .map(RegisteredCommands::persisted_overrides)
                .unwrap_or_default();
            if next.is_default(entry.confirmable) {
                overrides.remove(command_id);
            } else {
                overrides.insert(command_id.to_owned(), next);
            }
            (entry.confirmable, next, overrides)
        };
        let path = self
            .store
            .extension_configuration_file(extension_id)
            .map_err(|error| {
                OperationError::with_detail(Code::InvalidConfiguration, error.to_string())
            })?;
        let stored = self.store.load::<ExtensionConfigurationFile>(&path).ok();
        let update_value = if next_preference.is_default(target_confirmable) {
            None
        } else {
            let normalized = CommandPreference {
                enabled: next_preference.enabled,
                require_confirmation: if target_confirmable
                    && next_preference.require_confirmation != Some(true)
                {
                    next_preference.require_confirmation
                } else {
                    None
                }
            };
            Some(serde_json::to_value(normalized).map_err(|error| {
                OperationError::with_detail(Code::PreferencesSaveFailed, error.to_string())
            })?)
        };
        if stored
            .as_ref()
            .is_some_and(|stored| stored.validate_format().is_ok())
        {
            self.store
                .update_object::<ExtensionConfigurationFile>(
                    &path,
                    "commands",
                    [(command_id.to_owned(), update_value)],
                    ExtensionConfigurationFile::validate_format
                )
                .map_err(|error| {
                    OperationError::with_detail(Code::PreferencesSaveFailed, error.to_string())
                })?;
        } else {
            let values = self
                .registered
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .get(extension_id)
                .map(|entry| entry.values.clone())
                .unwrap_or_default();
            let normalized_overrides = persisted_overrides
                .into_iter()
                .map(|(id, pref)| {
                    let require_confirmation = if pref.require_confirmation == Some(false) {
                        Some(false)
                    } else {
                        None
                    };
                    (
                        id,
                        CommandPreference {
                            enabled: pref.enabled,
                            require_confirmation
                        }
                    )
                })
                .collect();
            let file = ExtensionConfigurationFile {
                format_version: nanika_config::CONFIG_FORMAT_VERSION,
                values,
                commands: normalized_overrides
            };
            self.store.save(&path, &file).map_err(|error| {
                OperationError::with_detail(Code::PreferencesSaveFailed, error.to_string())
            })?;
        }

        let mut registered = self
            .registered_commands
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let group = registered
            .get_mut(extension_id)
            .ok_or_else(|| OperationError::new(Code::ExtensionUnavailable))?;
        let entry = group
            .commands
            .iter_mut()
            .find(|command| command.definition.command == command_id)
            .ok_or_else(|| OperationError::new(Code::InvalidConfiguration))?;
        entry.preference = next_preference;
        let updated = _runtime_command(entry);
        let prefs = group.preferences();
        self._revision.fetch_add(1, Ordering::Release);
        Ok((updated, prefs))
    }

    pub(crate) fn register(
        &self,
        extension_id: &str,
        contribution: Option<&ConfigurationContribution>
    ) -> Result<ExtensionConfiguration, String> {
        let Some(contribution) = contribution else {
            return Ok(ExtensionConfiguration::default());
        };
        contribution
            .validate()
            .map_err(|error| format!("invalid configuration schema: {error}"))?;
        let values = self._load_values(extension_id, contribution);
        let mut registered = self
            .registered
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        match registered.entry(extension_id.to_owned()) {
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(RegisteredConfiguration {
                    revision: self._revision.fetch_add(1, Ordering::Release) + 1,
                    contribution: contribution.clone(),
                    values: values.clone(),
                    effective: None
                });
            }
            std::collections::hash_map::Entry::Occupied(_) => {
                return Err(format!(
                    "extension configuration is already registered: {extension_id}"
                ));
            }
        }
        Ok(ExtensionConfiguration::new(values))
    }

    pub(crate) fn prepare(
        self: &Arc<Self>,
        extension_id: &str,
        key: String,
        value: Value
    ) -> Result<ConfigurationOperation, OperationError> {
        self._prepare(extension_id, key, value, None)
    }

    pub(crate) fn prepare_menu(
        self: &Arc<Self>,
        extension_id: &str,
        key: String,
        value: bool,
        revision: u64
    ) -> Result<ConfigurationOperation, OperationError> {
        self._prepare(extension_id, key, Value::Bool(value), Some(revision))
    }

    pub(crate) fn persist(
        &self,
        extension_id: &str,
        key: &str,
        value: Value
    ) -> Result<(), String> {
        let (contribution, mut effective) = {
            let registered = self
                .registered
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let current = registered
                .get(extension_id)
                .expect("reserved configuration");
            (current.contribution.clone(), current.values.clone())
        };
        // The caller owns the per-extension reservation through persistence and publication.
        effective.insert(key.to_owned(), value);
        contribution.validate_values(&effective)?;
        let path = self
            .store
            .extension_configuration_file(extension_id)
            .map_err(|error| error.to_string())?;
        let stored = self.store.load::<ExtensionConfigurationFile>(&path).ok();
        if stored.as_ref().is_some_and(|stored| {
            stored.validate_format().is_ok()
                && stored
                    .values
                    .keys()
                    .all(|key| contribution.properties.contains_key(key))
        }) {
            let updates = effective
                .iter()
                .map(|(key, value)| (key.clone(), Some(value.clone())))
                .collect::<Vec<_>>();
            self.store
                .update_object::<ExtensionConfigurationFile>(&path, "values", updates, |stored| {
                    stored.validate_format()?;
                    contribution.validate_values(&stored.values)
                })
                .map_err(|error| error.to_string())?;
        } else {
            let commands = self
                .registered_commands
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .get(extension_id)
                .map(RegisteredCommands::persisted_overrides)
                .unwrap_or_default();
            self.store
                .save(
                    &path,
                    &ExtensionConfigurationFile {
                        format_version: nanika_config::CONFIG_FORMAT_VERSION,
                        values: effective.clone(),
                        commands
                    }
                )
                .map_err(|error| error.to_string())?;
        }

        let mut registered = self
            .registered
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let current = registered
            .get_mut(extension_id)
            .ok_or_else(|| format!("extension configuration disappeared: {extension_id}"))?;
        current.values = effective.clone();
        current.revision = self._revision.fetch_add(1, Ordering::Release) + 1;
        Ok(())
    }

    pub(crate) fn set_effective(
        &self,
        extension_id: &str,
        configuration: Option<ExtensionConfiguration>
    ) {
        let mut registered = self
            .registered
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let current = registered
            .get_mut(extension_id)
            .expect("reserved configuration");
        current.effective = configuration.map(ExtensionConfiguration::into_values);
        current.revision = self._revision.fetch_add(1, Ordering::Release) + 1;
    }

    pub(crate) fn outcome(
        &self,
        extension_id: &str,
        error: Option<crate::ConfigurationSaveError>
    ) -> ConfigurationSaveOutcome {
        let registered = self
            .registered
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let current = registered
            .get(extension_id)
            .expect("registered configuration");
        let visible = current
            .contribution
            .for_platform(nanika_platform::target_platform());
        let filter = |values: &BTreeMap<String, Value>| {
            values
                .iter()
                .filter(|(key, _)| visible.properties.contains_key(*key))
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect()
        };
        ConfigurationSaveOutcome {
            revision: current.revision,
            values: filter(&Self::_values(current)),
            saved: filter(&current.values),
            effective: current.effective.as_ref().map(filter),
            error
        }
    }

    pub(crate) fn close(&self) {
        self.operations.close();
    }

    pub(crate) fn wait_idle(&self) {
        self.operations.wait_idle();
    }

    /// Fresh processes receive durable intent, never a previous process's effective state.
    pub(crate) fn activation_configuration(
        &self,
        extension_id: &str
    ) -> nanika_protocol::ExtensionConfiguration {
        let registered = self
            .registered
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        registered
            .get(extension_id)
            .map(|entry| ExtensionConfiguration::new(entry.values.clone()))
            .unwrap_or_default()
    }

    pub(crate) fn retire(&self, extension_id: &str) {
        if let Some(current) = self
            .registered
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get_mut(extension_id)
        {
            current.effective = None;
            current.revision = self._revision.fetch_add(1, Ordering::Release) + 1;
        }
    }

    pub(crate) fn revision(&self) -> u64 {
        self._revision.load(Ordering::Acquire)
    }

    pub(crate) fn property_schema(
        &self,
        extension_id: &str,
        key: &str
    ) -> Option<(u64, nanika_extension_package::ConfigurationSchema)> {
        let registered = self
            .registered
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let current = registered.get(extension_id)?;
        let visible = current
            .contribution
            .for_platform(nanika_platform::target_platform());
        let property = visible.properties.get(key)?;
        Some((current.revision, property.schema.clone()))
    }

    pub(crate) fn snapshots(&self) -> Vec<RuntimeExtensionConfiguration> {
        let registered = self
            .registered
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let platform = nanika_platform::target_platform();
        let mut snapshots = registered
            .iter()
            .map(|(extension_id, registered)| {
                let contribution = registered.contribution.for_platform(platform);
                let filter = |values: &BTreeMap<String, Value>| {
                    values
                        .iter()
                        .filter(|(key, _)| contribution.properties.contains_key(*key))
                        .map(|(key, value)| (key.clone(), value.clone()))
                        .collect()
                };
                let values = filter(&Self::_values(registered));
                let saved = filter(&registered.values);
                let effective = registered.effective.as_ref().map(filter);
                RuntimeExtensionConfiguration {
                    revision: registered.revision,
                    extension_id: extension_id.clone(),
                    contribution,
                    values,
                    saved,
                    effective
                }
            })
            .collect::<Vec<_>>();
        snapshots.sort_by(|left, right| left.extension_id.cmp(&right.extension_id));
        snapshots
    }
    fn _load_command_overrides(
        &self,
        extension_id: &str,
        commands: &[CommandContribution]
    ) -> BTreeMap<String, CommandPreference> {
        let path = match self.store.extension_configuration_file(extension_id) {
            Ok(path) => path,
            Err(error) => {
                tracing::warn!(%extension_id, %error, "command configuration path is invalid; using defaults");
                return BTreeMap::new();
            }
        };
        let options = match self.store.options(&path) {
            Ok(options) => options,
            Err(error) => {
                tracing::warn!(%extension_id, %error, "command configuration could not be loaded; using defaults");
                return BTreeMap::new();
            }
        };
        let known: HashMap<&str, bool> = commands
            .iter()
            .map(|command| {
                (
                    command.command.as_str(),
                    command.action.confirmation_title.is_some()
                )
            })
            .collect();
        let raw = options.get("commands", BTreeMap::<String, Value>::new());
        let mut overrides = BTreeMap::new();
        for (command_id, value) in raw {
            let Some(&confirmable) = known.get(command_id.as_str()) else {
                tracing::warn!(%extension_id, %command_id, "unknown command override ignored");
                continue;
            };
            match serde_json::from_value::<CommandPreference>(value) {
                Ok(mut preference) => {
                    if !confirmable && preference.require_confirmation.is_some() {
                        tracing::warn!(%extension_id, %command_id, "requireConfirmation ignored for non-confirmable command");
                        preference.require_confirmation = None;
                    }
                    overrides.insert(command_id, preference);
                }
                Err(error) => {
                    tracing::warn!(%extension_id, %command_id, %error, "invalid command override; using defaults");
                }
            }
        }
        overrides
    }

    fn _load_values(
        &self,
        extension_id: &str,
        contribution: &ConfigurationContribution
    ) -> BTreeMap<String, Value> {
        let path = match self.store.extension_configuration_file(extension_id) {
            Ok(path) => path,
            Err(error) => {
                tracing::warn!(%extension_id, %error, "configuration path is invalid; using defaults");
                return contribution.defaults();
            }
        };
        let mut values = contribution.defaults();
        let options = match self.store.options(&path) {
            Ok(options) => options,
            Err(error) => {
                tracing::warn!(%extension_id, %error, "configuration could not be loaded; using defaults");
                return values;
            }
        };
        let stored = options.get("values", BTreeMap::<String, Value>::new());
        for (key, mut value) in stored {
            let Some(property) = contribution.properties.get(&key) else {
                tracing::warn!(%extension_id, %key, "unknown setting ignored");
                continue;
            };
            // Recover independent directory entries on read. Writes still validate the full input.
            let schema = &property.schema;
            if schema.is_directory_list()
                && let (Some(items), Some(paths)) = (&schema.items, value.as_array_mut())
            {
                paths.retain(|path| {
                    items.validate_value(path).is_ok()
                        && path.as_str().is_some_and(|path| {
                            std::path::Path::new(path).is_absolute()
                                && !path.chars().any(char::is_control)
                        })
                });
            }
            match schema.validate_value(&value) {
                Ok(()) => {
                    values.insert(key, value);
                }
                Err(error) => {
                    tracing::warn!(%extension_id, %key, %error, "invalid setting; using its default")
                }
            }
        }
        values
    }

    fn _prepare(
        self: &Arc<Self>,
        extension_id: &str,
        key: String,
        value: Value,
        menu_revision: Option<u64>
    ) -> Result<ConfigurationOperation, OperationError> {
        let mut registered = self
            .registered
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let reservation = self.operations.reserve(extension_id)?;
        let current = registered.get_mut(extension_id).ok_or_else(|| {
            OperationError::with_detail(Code::ExtensionConfigurationUnavailable, extension_id)
        })?;
        let visible = current
            .contribution
            .for_platform(nanika_platform::target_platform());
        if let Some(revision) = menu_revision {
            if revision != current.revision {
                return Err(OperationError::new(Code::ConfigurationChanged));
            }
            if !visible.exposes_menu_item(
                &nanika_extension_package::ConfigurationMenuItem::Toggle { key: key.clone() }
            ) {
                return Err(OperationError::new(Code::ConfigurationPropertyUnavailable));
            }
        }
        let property = visible.properties.get(&key).ok_or_else(|| {
            OperationError::with_detail(Code::ConfigurationPropertyUnavailable, &key)
        })?;
        let persistence = property.persistence;
        let mut values = Self::_values(current);
        values.insert(key.clone(), value.clone());
        current
            .contribution
            .validate_values(&values)
            .map_err(|detail| OperationError::with_detail(Code::InvalidConfiguration, detail))?;
        Ok(ConfigurationOperation {
            _reservation: reservation,
            registry: Arc::clone(self),
            extension_id: extension_id.to_owned(),
            key,
            value,
            persistence,
            configuration: ExtensionConfiguration::new(values)
        })
    }

    fn _values(current: &RegisteredConfiguration) -> BTreeMap<String, Value> {
        let mut values = current.values.clone();
        if let Some(effective) = &current.effective {
            for (key, property) in &current.contribution.properties {
                if property.persistence == ConfigurationPersistence::AfterApply
                    && let Some(value) = effective.get(key)
                {
                    values.insert(key.clone(), value.clone());
                }
            }
        }
        values
    }
}

fn _runtime_command(entry: &RegisteredCommand) -> RuntimeExtensionCommand {
    RuntimeExtensionCommand {
        command: entry.definition.command.clone(),
        title: entry.definition.title.clone(),
        description: entry.definition.description.clone(),
        icon: entry.definition.action.icon,
        package_icon: entry.definition.icon.clone(),
        style: entry.definition.action.style,
        confirmable: entry.confirmable,
        enabled: entry.preference.enabled,
        require_confirmation: entry
            .preference
            .effective_require_confirmation(entry.confirmable),
        search_values: entry.search_values.clone()
    }
}
