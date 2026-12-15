use super::AntigravityAdapter;
use crate::{ProviderAdapter, ProviderInput, ProviderPrompt};
use nanika_platform::{ExecutableCandidate, ResolvedExecutable};
use nanika_protocol::ConversationPromptPart;

#[test]
fn slash_commands_route_local_and_native_commands_explicitly() {
    let adapter: &dyn ProviderAdapter = &AntigravityAdapter;
    let native = vec!["/review".to_owned(), "/test ".to_owned()];

    assert_eq!(
        adapter.parse_input(&"/new".into(), &native),
        Ok(ProviderInput::New)
    );
    assert_eq!(
        adapter.parse_input(&"/resume".into(), &native),
        Ok(ProviderInput::History)
    );
    assert_eq!(
        adapter.parse_input(&"/permissions".into(), &native),
        Ok(ProviderInput::Permissions)
    );
    assert_eq!(
        adapter.parse_input(&"/review".into(), &native),
        Ok(ProviderInput::Prompt("/review".into()))
    );
    assert_eq!(
        adapter.parse_input(&"/test crate".into(), &native),
        Ok(ProviderInput::Prompt("/test crate".into()))
    );
    assert!(adapter.parse_input(&"/unknown".into(), &native).is_err());

    let attachment = ProviderPrompt {
        parts: vec![
            ConversationPromptPart::Text {
                text: "/review".into()
            },
            ConversationPromptPart::File {
                id: "1".into(),
                name: "a.rs".into(),
                path: "/tmp/a.rs".into(),
                size: 10,
                image: false
            },
        ]
    };
    assert!(adapter.parse_input(&attachment, &native).is_err());
}

#[test]
fn login_errors_do_not_misclassify_generic_tool_401_responses() {
    let adapter: &dyn ProviderAdapter = &AntigravityAdapter;
    assert!(
        adapter
            .explain_error("Please run `agy --login` to authenticate")
            .is_some()
    );
    assert!(adapter.explain_error("Authentication required").is_some());
    assert!(
        adapter
            .explain_error("generic HTTP 401 unauthorized response from tool")
            .is_none()
    );
    assert!(adapter.explain_error("design info printed").is_none());
}

#[test]
fn launch_command_runs_acp_stdio() {
    let executable = ResolvedExecutable {
        candidate: ExecutableCandidate::inspect(&std::env::current_exe().unwrap()).unwrap(),
        search_path: "/usr/local/bin:/usr/bin".into()
    };
    let dir = std::env::temp_dir();
    let command = AntigravityAdapter::launch_command(&executable, &dir).unwrap();
    let args: Vec<_> = command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    assert_eq!(args, vec!["acp", "--stdio"]);

    let adapter: &dyn ProviderAdapter = &AntigravityAdapter;
    assert!(adapter.looks_like_network_error("unknown model key MODEL_PLACEHOLDER_M532"));
    assert!(adapter.looks_like_network_error("FAILED_PRECONDITION: upstream timeout"));
    assert!(!crate::proxy_probe::looks_like_network_error(
        "unknown model key MODEL_PLACEHOLDER_M532"
    ));

    let mut command = command;
    crate::session::AgentProcess::apply_proxy(&mut command, Some("http://127.0.0.1:8888"));
    let envs: std::collections::BTreeMap<String, String> = command
        .get_envs()
        .filter_map(|(k, v)| {
            Some((
                k.to_string_lossy().into_owned(),
                v?.to_string_lossy().into_owned()
            ))
        })
        .collect();
    assert_eq!(
        envs.get("HTTP_PROXY").map(String::as_str),
        Some("http://127.0.0.1:8888")
    );
    assert_eq!(
        envs.get("HTTPS_PROXY").map(String::as_str),
        Some("http://127.0.0.1:8888")
    );
}
