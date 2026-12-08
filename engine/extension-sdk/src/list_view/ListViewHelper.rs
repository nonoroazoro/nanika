use std::num::NonZeroU32;

use nanika_protocol::{MAX_VIEW_ITEMS, View};

use crate::ListWindow;

/// Shared validation helpers for paginated and selectable list views.
pub struct ListViewHelper;

impl ListViewHelper {
    /// Checks that an incoming `ViewEvent` targets the active revision.
    pub fn validate_revision(current: u64, requested: u64) -> Result<(), &'static str> {
        if current != requested {
            return Err("view revision is stale");
        }
        Ok(())
    }

    /// Computes the next safe monotonic view revision within IEEE-754 integer precision.
    pub fn next_revision(current: u64) -> Result<u64, &'static str> {
        let next = current
            .checked_add(1)
            .ok_or("Reopen the view before continuing.")?;
        nanika_protocol::validate_view_revision(next)
            .map_err(|_| "Reopen the view before continuing.")?;
        Ok(next)
    }

    /// Validates a `ViewEvent::ListRangeChanged` against the active list collection.
    pub fn validate_range(
        view: &View,
        collection_id: &str,
        offset: usize,
        count: NonZeroU32
    ) -> Result<ListWindow, &'static str> {
        let View::List { list } = view else {
            return Err("View is not a list.");
        };
        if collection_id != list.collection_id
            || count.get() as usize > MAX_VIEW_ITEMS
            || offset > list.total()
            || (offset == list.total() && offset != 0)
        {
            return Err("The requested collection range is no longer available.");
        }
        Ok(ListWindow {
            offset,
            count: count.get() as usize
        })
    }

    /// Resolves a collection selection index against the active collection snapshot.
    pub fn resolve_selection<'a>(
        view: &View,
        collection_id: &str,
        matching_ids: &'a [String],
        index: usize
    ) -> Result<&'a str, &'static str> {
        let View::List { list } = view else {
            return Err("View is not a list.");
        };
        matching_ids
            .get(index)
            .filter(|_| list.collection_id == collection_id)
            .map(String::as_str)
            .ok_or("The requested collection selection is no longer available.")
    }
}
