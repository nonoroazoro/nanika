/// Parameters for executing a root-search candidate action and recording usage.
pub struct RuntimeInvocation<'a> {
    pub extension_id: &'a str,
    pub entry_id: &'a str,
    pub action_id: &'a str,
    pub query_context: &'a str,
    pub invocation: nanika_protocol::ActionInvocation,
    pub disable_confirmation: bool
}
