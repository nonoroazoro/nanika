use nanika_extension_chat::ProviderInstallation;

pub(crate) enum ChatEvent {
    Session {
        owner: u64,
        event: Box<nanika_extension_chat::session::SessionEvent>
    },
    SessionClosed {
        owner: u64,
        error: Option<String>
    },
    History {
        event: Box<nanika_extension_chat::session::SessionEvent>
    },
    HistoryClosed {
        error: Option<String>
    },
    Discovered {
        ticket: u64,
        result: std::io::Result<Vec<ProviderInstallation>>
    },
    ProxyTested {
        request_id: String,
        generation: u64,
        result: Result<u64, String>
    },
    ProxyDiagnosed {
        owner: u64,
        proxy: String,
        error: String,
        reachable: bool
    }
}
