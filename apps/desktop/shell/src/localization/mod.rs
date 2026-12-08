#[path = "host_resources.rs"]
pub(crate) mod host_resources;
#[path = "LocalizationReadPermit.rs"]
mod localization_read_permit;
#[path = "LocalizationResourceRequest.rs"]
mod localization_resource_request;
#[path = "NativeLocalization.rs"]
mod native_localization;
#[path = "NativeLocalizationState.rs"]
mod native_localization_state;

pub(crate) use localization_read_permit::LocalizationReadPermit;
pub(crate) use localization_resource_request::LocalizationResourceRequest;
pub(crate) use native_localization::NativeLocalization;
