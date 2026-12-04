use crate::session::SessionEvent;
use serde_json::Value;
use std::io;

pub(super) fn publish(
    events: &impl Fn(SessionEvent) -> std::io::Result<()>,
    event: SessionEvent
) -> io::Result<()> {
    events(event).map_err(io::Error::other)
}

pub(super) fn text(
    events: &impl Fn(SessionEvent) -> std::io::Result<()>,
    thread: &str,
    id: &str,
    text: &str
) -> io::Result<()> {
    publish(
        events,
        SessionEvent::Message {
            session: thread.into(),
            message: crate::ProviderMessage::new(
                id.into(),
                nanika_protocol::ConversationMessageRole::Assistant,
                text.into()
            ),
            append: true
        }
    )
}

pub(super) fn title(
    events: &impl Fn(SessionEvent) -> std::io::Result<()>,
    thread: &str,
    name: &str
) -> io::Result<()> {
    publish(
        events,
        SessionEvent::Title {
            session: thread.into(),
            title: Some(name.into())
        }
    )
}

pub(super) fn string<'a>(value: &'a Value, field: &str) -> io::Result<&'a str> {
    value
        .get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| io::Error::other(format!("Native response has no {field}.")))
}

pub(super) fn identifier<'a>(value: &'a Value, field: &str) -> io::Result<&'a str> {
    let id = string(value, field)?;
    if id.is_empty() || id.len() > 128 || id.chars().any(char::is_control) {
        return Err(io::Error::other(format!("Invalid native {field}.")));
    }
    Ok(id)
}
