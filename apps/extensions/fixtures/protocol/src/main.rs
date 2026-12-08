//! Minimal child-process fixture for host supervisor tests.

#[path = "ConversationFixture.rs"]
mod conversation_fixture;
#[path = "FixtureConfig.rs"]
mod fixture_config;
#[path = "FixtureState.rs"]
mod fixture_state;

use fixture_config::FixtureConfig;
use fixture_state::FixtureState;
use nanika_extension_sdk::ExtensionRuntime;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if FixtureConfig::is_conversation_mode(&arguments) {
        return conversation_fixture::ConversationFixture::run();
    }
    if let Some(path) = arguments
        .iter()
        .find_map(|argument| argument.strip_prefix("--block-input="))
    {
        let root = std::path::Path::new(path);
        std::fs::write(root.join("ready"), b"ready")?;
        while !root.join("release").exists() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        return Ok(());
    }
    let config = FixtureConfig::from_args(arguments);
    if config.has("--write-stderr") {
        eprint!("{}", "fixture-stderr-".repeat(1024));
    }
    ExtensionRuntime::run(FixtureState::new(config))
}
