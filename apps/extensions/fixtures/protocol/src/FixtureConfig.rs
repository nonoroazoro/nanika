use std::io;
use std::path::PathBuf;

pub(crate) struct FixtureConfig {
    pub(crate) arguments: Vec<String>,
    pub(crate) error_after_initialize: bool,
    pub(crate) incremental_query: bool,
    pub(crate) hang_invoke: Option<PathBuf>,
    pub(crate) mark_refresh: Option<PathBuf>,
    pub(crate) request_launch_on_invoke: bool,
    pub(crate) request_launch_on_view: bool,
    pub(crate) cancellation_query: Option<PathBuf>,
    pub(crate) cancellation_invoke: Option<PathBuf>,
    pub(crate) complete_on_cancel: bool,
    pub(crate) cancel_patch_once: bool
}

impl FixtureConfig {
    pub(crate) fn from_args(arguments: Vec<String>) -> Self {
        let has = |flag: &str| arguments.iter().any(|arg| arg == flag);
        let value_of = |prefix: &str| {
            arguments
                .iter()
                .find_map(|arg| arg.strip_prefix(prefix).map(PathBuf::from))
        };
        Self {
            error_after_initialize: has("--error-after-initialize"),
            incremental_query: has("--incremental-query"),
            hang_invoke: value_of("--hang-invoke="),
            mark_refresh: value_of("--mark-refresh="),
            request_launch_on_invoke: has("--request-launch-on-invoke"),
            request_launch_on_view: has("--request-launch-on-view"),
            cancellation_query: value_of("--cancel-query="),
            cancellation_invoke: value_of("--cancel-invoke="),
            complete_on_cancel: has("--complete-on-cancel"),
            cancel_patch_once: has("--cancel-patch-once"),
            arguments
        }
    }

    pub(crate) fn has(&self, flag: &str) -> bool {
        self.arguments.iter().any(|arg| arg == flag)
    }

    pub(crate) fn data_root(&self) -> Option<PathBuf> {
        self.arguments
            .iter()
            .find_map(|arg| arg.strip_prefix("--data-root=").map(PathBuf::from))
    }

    pub(crate) fn cache_root(&self) -> Option<&str> {
        self.arguments
            .iter()
            .find_map(|arg| arg.strip_prefix("--cache-root="))
    }

    pub(crate) fn background_work_active(&self, initialized_id: Option<&str>) -> bool {
        self.has("--background-work")
            || self.data_root().is_some_and(|root| {
                root.join(format!(
                    "background-work-{}",
                    initialized_id.unwrap_or_default()
                ))
                .exists()
            })
    }

    pub(crate) fn wait_for_release(&self, request_id: &str) -> io::Result<()> {
        let Some(root) = self.data_root() else {
            return Ok(());
        };
        let blocker = root.join(format!("{request_id}.block"));
        if blocker.exists() {
            std::fs::write(root.join(format!("{request_id}.entered")), b"waiting")?;
            while blocker.exists() {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        Ok(())
    }

    pub(crate) fn is_conversation_mode(arguments: &[String]) -> bool {
        arguments.iter().any(|arg| arg == "--conversation")
            || arguments
                .iter()
                .find_map(|arg| arg.strip_prefix("--data-root=").map(PathBuf::from))
                .is_some_and(|root| root.join("conversation-fixture").exists())
    }
}
