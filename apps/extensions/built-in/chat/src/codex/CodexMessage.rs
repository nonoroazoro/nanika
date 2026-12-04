use super::CodexRpcError;
use serde_json::Value;
use std::io;

/// App Server uses bidirectional JSONL RPC without the `jsonrpc` header.
#[derive(Debug)]
pub(crate) enum CodexMessage {
    Response {
        id: Value,
        result: Result<Value, CodexRpcError>
    },
    Request {
        id: Value,
        method: String,
        params: Value
    },
    Notification {
        method: String,
        params: Value
    }
}

impl CodexMessage {
    pub(crate) fn parse(bytes: &[u8]) -> io::Result<Self> {
        let value: Value = serde_json::from_slice(bytes)?;
        let fields = value
            .as_object()
            .ok_or_else(|| Self::_invalid("Codex frame must be an object."))?;
        if fields
            .get("jsonrpc")
            .is_some_and(|version| version != "2.0")
        {
            return Err(Self::_invalid("Invalid Codex RPC version."));
        }
        let id = fields.get("id");
        if id.is_some_and(|id| !Self::valid_id(id)) {
            return Err(Self::_invalid("Invalid Codex request ID."));
        }
        let result = fields.get("result");
        let error = fields.get("error");
        if let Some(method) = fields.get("method") {
            let method = method
                .as_str()
                .filter(|method| {
                    !method.is_empty()
                        && method.len() <= 256
                        && !method.chars().any(char::is_control)
                })
                .ok_or_else(|| Self::_invalid("Invalid Codex method."))?;
            if result.is_some() || error.is_some() {
                return Err(Self::_invalid("Ambiguous Codex request/response frame."));
            }
            let params = fields.get("params").cloned().unwrap_or(Value::Null);
            return Ok(match id {
                Some(id) => Self::Request {
                    id: id.clone(),
                    method: method.into(),
                    params
                },
                None => Self::Notification {
                    method: method.into(),
                    params
                }
            });
        }
        let id = id.ok_or_else(|| Self::_invalid("Codex response has no request ID."))?;
        if fields.contains_key("params") {
            return Err(Self::_invalid(
                "Codex response contains request parameters."
            ));
        }
        let result = match (result, error) {
            (Some(result), None) => Ok(result.clone()),
            (None, Some(error)) => Err(serde_json::from_value(error.clone())?),
            _ => return Err(Self::_invalid("Ambiguous Codex response outcome."))
        };
        Ok(Self::Response {
            id: id.clone(),
            result
        })
    }

    pub(crate) fn valid_id(id: &Value) -> bool {
        id.as_i64().is_some()
            || id
                .as_str()
                .is_some_and(|id| id.len() <= 128 && !id.chars().any(char::is_control))
    }

    fn _invalid(message: &'static str) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidData, message)
    }
}
