use super::CodexAdapter;
use crate::{Provider, ProviderAdapter, ProviderInput};

#[test]
fn commands_keep_provider_syntax_and_do_not_fall_back_to_prompts() {
    let adapter: &dyn ProviderAdapter = &CodexAdapter;
    assert_eq!(
        adapter.parse_input(&"hello /rename".into()),
        Ok(ProviderInput::Prompt("hello /rename".into()))
    );
    assert_eq!(
        adapter.parse_input(&"/rename\tNew title".into()),
        Ok(ProviderInput::Rename("New title".into()))
    );
    assert_eq!(adapter.parse_input(&"/new".into()), Ok(ProviderInput::New));
    assert_eq!(
        adapter.parse_input(&"/resume".into()),
        Ok(ProviderInput::History)
    );
    assert_eq!(
        adapter.parse_input(&"/permissions".into()),
        Ok(ProviderInput::Permissions)
    );
    for invalid in [
        "/unknown",
        "/new ignored",
        "/rename",
        "/rename title\nother"
    ] {
        assert!(adapter.parse_input(&invalid.into()).is_err(), "{invalid}");
    }
    for completion in adapter.completions() {
        let input = if completion.ends_with(' ') {
            format!("{completion}Title")
        } else {
            completion
        };
        assert!(
            adapter.parse_input(&input.as_str().into()).is_ok(),
            "{input}"
        );
    }
}

#[test]
fn unsupported_providers_never_use_the_codex_implementation() {
    for provider in Provider::ALL
        .into_iter()
        .filter(|provider| *provider != Provider::Codex)
    {
        assert!(
            matches!(provider.adapter(), Err(error) if error.kind() == std::io::ErrorKind::Unsupported)
        );
    }
}

#[test]
fn writer_conflicts_have_guidance_without_reinterpreting_unknown_errors() {
    let adapter = CodexAdapter;
    assert!(
        adapter
            .explain_error(
                "thread 01a18b3a-a268-7150-8664-de644d9298a5 already has an active writer"
            )
            .is_some()
    );
    for error in [
        "network failed",
        "thread example already has an active writer",
        "output: thread 01a18b3a-a268-7150-8664-de644d9298a5 already has an active writer"
    ] {
        assert!(adapter.explain_error(error).is_none());
    }
}

#[test]
fn structured_prompts_keep_order_and_commands_are_validated_by_codex() {
    use crate::ProviderPrompt;
    use nanika_protocol::ConversationPromptPart;
    let mut prompt = ProviderPrompt {
        parts: vec![
            ConversationPromptPart::Text {
                text: "Compare ".into()
            },
            ConversationPromptPart::File {
                id: "image-1".into(),
                name: "screenshot.png".into(),
                path: "/tmp/screenshot.png".into(),
                size: 128,
                image: true
            },
            ConversationPromptPart::Text {
                text: " with this log".into()
            },
        ]
    };
    assert_eq!(
        CodexAdapter.parse_input(&prompt),
        Ok(ProviderInput::Prompt(prompt.clone()))
    );
    prompt.parts[0] = ConversationPromptPart::Text {
        text: "/rename ".into()
    };
    assert!(CodexAdapter.parse_input(&prompt).is_err());
    // An attachment name is presentation, never a provider command.
    prompt.parts.remove(0);
    if let ConversationPromptPart::File { name, .. } = &mut prompt.parts[0] {
        *name = "/new".into();
    }
    assert_eq!(
        CodexAdapter.parse_input(&prompt),
        Ok(ProviderInput::Prompt(prompt.clone()))
    );
}

#[test]
fn launch_command_preserves_selected_cli_path_and_explicit_directory() {
    use nanika_platform::{ExecutableCandidate, ResolvedExecutable};
    use std::ffi::OsStr;

    let root = std::env::temp_dir();
    let cli = ResolvedExecutable {
        candidate: ExecutableCandidate::inspect(&std::env::current_exe().unwrap()).unwrap(),
        search_path: std::env::join_paths([root.join("selected-cli-bin"), root.join("system-bin")])
            .unwrap()
    };
    assert_eq!(
        CodexAdapter::launch_command(&cli, std::path::Path::new("relative"))
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::InvalidInput
    );
    let command = CodexAdapter::launch_command(&cli, &root).unwrap();
    assert_eq!(command.get_current_dir(), Some(root.as_path()));
    assert_eq!(command.get_program(), cli.candidate.launch_path.as_os_str());
    let env: std::collections::BTreeMap<_, _> = command.get_envs().collect();
    assert_eq!(
        env.get(OsStr::new("PATH")),
        Some(&Some(cli.search_path.as_os_str()))
    );
    let args: Vec<_> = command.get_args().collect();
    assert_eq!(args, ["app-server", "--stdio"]);
}
