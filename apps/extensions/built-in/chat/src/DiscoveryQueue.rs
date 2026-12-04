use nanika_extension_chat::ChatConfig;

#[derive(Default)]
pub(crate) struct DiscoveryQueue {
    pub next: Option<(u64, ChatConfig)>,
    pub closed: bool
}
