use std::collections::{BTreeMap, HashMap};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering}
};

use nanika_config::{ConfigStore, ExtensionConfigurationFile};
use nanika_extension_package::{ConfigurationContribution, ConfigurationPersistence};
use nanika_protocol::ExtensionConfiguration;
use serde_json::Value;

use crate::{
    ConfigurationApplication, ConfigurationSaveError, ConfigurationSaveOutcome,
    ExtensionOperationReservation, OperationError, OperationErrorCode as Code,
    RuntimeExtensionConfiguration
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

pub(crate) struct ExtensionConfigurationRegistry {
    _revision: AtomicU64,
    store: ConfigStore,
    registered: Mutex<HashMap<String, RegisteredConfiguration>>,
    pub(crate) operations: Arc<crate::ExtensionOperationGate>
}

impl ExtensionConfigurationRegistry {
    pub(crate) fn new(store: ConfigStore) -> Self {
        Self {
            _revision: AtomicU64::new(0),
            store,
            registered: Mutex::new(HashMap::new()),
            operations: Arc::new(crate::ExtensionOperationGate::default())
        }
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
            self.store
                .save(&path, &ExtensionConfigurationFile::new(effective.clone()))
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
        for (key, value) in stored {
            match contribution.properties.get(&key) {
                Some(property) => match property.schema.validate_value(&value) {
                    Ok(()) => {
                        values.insert(key, value);
                    }
                    Err(error) => {
                        tracing::warn!(%extension_id, %key, %error, "invalid setting; using its default")
                    }
                },
                None => tracing::warn!(%extension_id, %key, "unknown setting ignored")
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
