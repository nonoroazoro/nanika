use serde::{Deserialize, Serialize};

use crate::LocalizedText;

use crate::{DetailView, ListLayout, ListSection, ViewFilter};

#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ListView {
    /// Whether a range request near the known prefix end can request a continuation.
    /// Appends preserve collection identity and existing item positions.
    /// False also covers loading and failure states; it does not establish an exhaustive total.
    pub has_more: bool,
    pub title: LocalizedText,
    pub search_placeholder: LocalizedText,
    pub search_text: String,
    pub empty_title: LocalizedText,
    pub empty_description: LocalizedText,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub empty_configuration: Option<crate::ViewConfigurationControl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub empty_loading: Option<LocalizedText>,
    pub layout: ListLayout,
    pub sections: Vec<ListSection>,
    /// Query/order identity. Preserve for prefix appends; change when existing IDs or their order change,
    /// not when selection or the delivered window changes.
    pub collection_id: String,
    /// Independently delivered so moving the viewport never changes selection or actions.
    pub selection: Option<crate::ListSelection>,
    pub detail: Option<DetailView>,
    pub filter: Option<ViewFilter>
}

impl ListView {
    pub fn item(&self, id: &str) -> Option<&crate::ListItem> {
        self.sections
            .iter()
            .flat_map(|section| &section.items)
            .find(|item| item.id == id)
            .or_else(|| {
                self.selection
                    .as_ref()
                    .filter(|selection| selection.item.id == id)
                    .map(|selection| &selection.item)
            })
    }

    pub fn total(&self) -> usize {
        self.sections.iter().map(|section| section.total).sum()
    }
}
