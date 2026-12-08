use nanika_protocol::{Candidate, CatalogPublisher, Message};

use crate::{ExtensionError, ProtocolSender};

/// Manages incremental/full catalog batching and `CandidatesChanged` notifications.
#[derive(Default)]
pub struct CatalogChannel {
    _publisher: CatalogPublisher
}

impl CatalogChannel {
    /// Creates an empty catalog channel.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads and sends the next batch for an incoming `Message::CatalogRead`.
    pub fn read(
        &mut self,
        request_id: String,
        sender: &ProtocolSender
    ) -> Result<(), ExtensionError> {
        match self._publisher.read() {
            Ok(batch) => {
                sender.send(&Message::CatalogBatch { request_id, batch })?;
                Ok(())
            }
            Err(detail) => {
                sender.send_error(
                    Some(request_id),
                    "catalog_failed",
                    "error-read-catalog",
                    Some(&detail)
                )?;
                Ok(())
            }
        }
    }

    /// Acknowledges a host catalog transaction and emits `CandidatesChanged` if newer changes queued.
    pub fn acknowledge(
        &mut self,
        transaction: u64,
        sender: &ProtocolSender
    ) -> Result<(), ExtensionError> {
        let dirty = self
            ._publisher
            .acknowledge(transaction)
            .map_err(std::io::Error::other)?;
        if dirty {
            sender.send(&Message::CandidatesChanged)?;
        }
        Ok(())
    }

    /// Updates local catalog entries and emits `CandidatesChanged` if visible state changed.
    pub fn update<I, R>(
        &mut self,
        updated: I,
        removed: R,
        sender: &ProtocolSender
    ) -> Result<bool, ExtensionError>
    where
        I: IntoIterator<Item = Candidate>,
        R: IntoIterator<Item = String>
    {
        let changed = self._publisher.update(updated, removed);
        if changed {
            sender.send(&Message::CandidatesChanged)?;
        }
        Ok(changed)
    }

    /// Updates local catalog entries without emitting `CandidatesChanged` yet (for pre-init seeding).
    pub fn seed<I, R>(&mut self, updated: I, removed: R) -> bool
    where
        I: IntoIterator<Item = Candidate>,
        R: IntoIterator<Item = String>
    {
        self._publisher.update(updated, removed)
    }
}
