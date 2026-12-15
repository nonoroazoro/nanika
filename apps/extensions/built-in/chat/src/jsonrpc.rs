use crate::session::NdjsonStream;
use futures_lite::io::{AsyncRead, AsyncWrite};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{fmt, io, num::NonZeroUsize, time::Duration};

/// Native JSON-RPC error payload shared across RPC-based providers.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct JsonRpcError {
    pub code: i64,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>
}

impl fmt::Display for JsonRpcError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(detail) = self
            .data
            .as_ref()
            .and_then(|val| {
                val.get("details")
                    .and_then(Value::as_str)
                    .or_else(|| val.get("reason").and_then(Value::as_str))
                    .or_else(|| val.as_str())
            })
            .map(str::trim)
            .filter(|text| !text.is_empty() && !self.message.contains(*text))
        {
            write!(formatter, "{} ({detail})", self.message)
        } else {
            formatter.write_str(&self.message)
        }
    }
}

impl std::error::Error for JsonRpcError {}

/// Framing dialect for JSON-RPC NDJSON peers.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum JsonRpcStyle {
    /// Standard JSON-RPC 2.0 frames carrying `"jsonrpc": "2.0"`.
    Versioned,
    /// Bidirectional JSONL RPC without mandatory `"jsonrpc"` header or lenient non-object errors.
    Bare
}

pub(crate) struct JsonRpcExchangeOptions {
    pub(crate) max_frames: usize,
    pub(crate) max_bytes: u64,
    pub(crate) timeout: Duration,
    pub(crate) byte_budget_error: &'static str,
    pub(crate) frame_budget_error: &'static str,
    pub(crate) timeout_error: &'static str
}

#[derive(Debug)]
pub(crate) enum JsonRpcMessage {
    Response {
        id: Value,
        result: Result<Value, JsonRpcError>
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

impl JsonRpcMessage {
    pub(crate) fn parse(bytes: &[u8], style: JsonRpcStyle, label: &str) -> io::Result<Self> {
        let Value::Object(mut fields) = serde_json::from_slice::<Value>(bytes)? else {
            return Err(_invalid(format!("{label} frame must be an object.")));
        };
        if fields
            .get("jsonrpc")
            .is_some_and(|version| version != "2.0")
        {
            return Err(_invalid(format!("Invalid {label} RPC version.")));
        }

        if fields.contains_key("method") {
            let method = fields
                .get("method")
                .and_then(Value::as_str)
                .filter(|method| {
                    !method.is_empty()
                        && method.len() <= 256
                        && !method.chars().any(char::is_control)
                })
                .ok_or_else(|| _invalid(format!("Invalid {label} method.")))?
                .to_owned();
            if fields.contains_key("result") || fields.contains_key("error") {
                return Err(_invalid(format!(
                    "Ambiguous {label} request/response frame."
                )));
            }
            if let Some(id) = fields.get("id")
                && !id.is_null()
                && !Self::valid_id(id)
            {
                return Err(_invalid(format!("Invalid {label} request ID.")));
            }
            let params = fields.remove("params").unwrap_or(Value::Null);
            return match fields.remove("id") {
                None | Some(Value::Null) => Ok(Self::Notification { method, params }),
                Some(id) => Ok(Self::Request { id, method, params })
            };
        }

        if !fields.get("id").is_some_and(Self::valid_id) {
            return Err(_invalid(format!(
                "{label} response has invalid request ID."
            )));
        }
        if fields.contains_key("params") {
            return Err(_invalid(format!(
                "{label} response contains request parameters."
            )));
        }

        let id = fields.remove("id").unwrap_or(Value::Null);
        let result = fields.remove("result");
        let error = fields.remove("error");
        let outcome = match style {
            JsonRpcStyle::Bare => match (result, error) {
                (Some(result), None) => Ok(result),
                (None, Some(error)) => Err(serde_json::from_value(error)?),
                _ => return Err(_invalid(format!("Ambiguous {label} response outcome.")))
            },
            JsonRpcStyle::Versioned => match (result, error.filter(|error| !error.is_null())) {
                (Some(result), None) => Ok(result),
                (None, Some(error)) => Err(_parse_versioned_error(error, label)?),
                _ => return Err(_invalid(format!("Ambiguous {label} response outcome.")))
            }
        };

        Ok(Self::Response {
            id,
            result: outcome
        })
    }

    pub(crate) fn valid_id(id: &Value) -> bool {
        id.as_i64().is_some()
            || id.as_u64().is_some()
            || id.as_str().is_some_and(|id| {
                !id.is_empty() && id.len() <= 128 && !id.chars().any(char::is_control)
            })
    }
}

/// One bounded, pull-based JSON-RPC NDJSON transport over [`NdjsonStream`].
pub(crate) struct JsonRpcConnection<R, W> {
    _stream: NdjsonStream<R, W>,
    _style: JsonRpcStyle,
    _label: &'static str
}

impl<R: AsyncRead + Unpin, W: AsyncWrite + Unpin> JsonRpcConnection<R, W> {
    pub(crate) fn versioned(
        reader: R,
        writer: W,
        limit: NonZeroUsize,
        label: &'static str
    ) -> Self {
        Self {
            _stream: NdjsonStream::new(reader, writer, limit, label),
            _style: JsonRpcStyle::Versioned,
            _label: label
        }
    }

    pub(crate) fn bare(reader: R, writer: W, limit: NonZeroUsize, label: &'static str) -> Self {
        Self {
            _stream: NdjsonStream::new(reader, writer, limit, label),
            _style: JsonRpcStyle::Bare,
            _label: label
        }
    }

    /// Safe to interrupt while waiting: consumed bytes belong to this connection,
    /// rather than to the dropped read future.
    pub(crate) async fn next(&mut self) -> io::Result<JsonRpcMessage> {
        self.next_with(None).await
    }

    pub(crate) async fn next_with(
        &mut self,
        byte_budget: Option<(u64, u64, &str)>
    ) -> io::Result<JsonRpcMessage> {
        let style = self._style;
        let label = self._label;
        let message = self
            ._stream
            .next_with(|bytes| JsonRpcMessage::parse(bytes, style, label))
            .await?;
        if let Some((start_bytes, max_bytes, message_text)) = byte_budget
            && self._stream.received_bytes().saturating_sub(start_bytes) > max_bytes
        {
            return Err(io::Error::other(message_text.to_owned()));
        }
        Ok(message)
    }

    pub(crate) fn received_bytes(&self) -> u64 {
        self._stream.received_bytes()
    }

    pub(crate) async fn request(&mut self, id: u32, method: &str, params: Value) -> io::Result<()> {
        let mut frame = Map::new();
        if self._style == JsonRpcStyle::Versioned {
            frame.insert("jsonrpc".into(), json!("2.0"));
        }
        frame.insert("id".into(), json!(id));
        frame.insert("method".into(), json!(method));
        frame.insert("params".into(), params);
        self._stream.write_value(&Value::Object(frame)).await
    }

    pub(crate) async fn notify(&mut self, method: &str, params: Option<Value>) -> io::Result<()> {
        let mut frame = Map::new();
        if self._style == JsonRpcStyle::Versioned {
            frame.insert("jsonrpc".into(), json!("2.0"));
        }
        frame.insert("method".into(), json!(method));
        if let Some(params) = params {
            frame.insert("params".into(), params);
        }
        self._stream.write_value(&Value::Object(frame)).await
    }

    pub(crate) async fn respond(
        &mut self,
        id: Value,
        result: Result<Value, JsonRpcError>
    ) -> io::Result<()> {
        if !JsonRpcMessage::valid_id(&id) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("Invalid {} server request ID.", self._label)
            ));
        }
        let mut frame = Map::new();
        if self._style == JsonRpcStyle::Versioned {
            frame.insert("jsonrpc".into(), json!("2.0"));
        }
        frame.insert("id".into(), id);
        match result {
            Ok(result) => {
                frame.insert("result".into(), result);
            }
            Err(error) => {
                frame.insert("error".into(), serde_json::to_value(error)?);
            }
        }
        self._stream.write_value(&Value::Object(frame)).await
    }

    pub(crate) async fn exchange(
        &mut self,
        request: &mut u32,
        method: &str,
        params: Value,
        options: JsonRpcExchangeOptions,
        mut on_notification: impl FnMut(&str, &Value) -> io::Result<()>,
        mut on_other_response: impl FnMut(Value, Result<Value, JsonRpcError>) -> io::Result<()>
    ) -> io::Result<Value> {
        let id = next_id(request, self._label)?;
        let received = self._stream.received_bytes();
        futures_lite::future::race(
            async {
                self.request(id, method, params).await?;
                for _ in 0..options.max_frames {
                    let message = self
                        .next_with(Some((
                            received,
                            options.max_bytes,
                            options.byte_budget_error
                        )))
                        .await?;
                    match message {
                        JsonRpcMessage::Response {
                            id: response,
                            result
                        } if response.as_u64() == Some(u64::from(id)) => {
                            return result.map_err(io::Error::other);
                        }
                        JsonRpcMessage::Response {
                            id: response,
                            result
                        } => {
                            on_other_response(response, result)?;
                        }
                        JsonRpcMessage::Notification { method, params } => {
                            on_notification(&method, &params)?;
                        }
                        JsonRpcMessage::Request { id, .. } => {
                            self.respond(
                                id,
                                Err(JsonRpcError {
                                    code: -32601,
                                    message:
                                        "This control operation cannot authorize server requests."
                                            .into(),
                                    data: None
                                })
                            )
                            .await?;
                        }
                    }
                }
                Err(io::Error::other(options.frame_budget_error))
            },
            async {
                async_io::Timer::after(options.timeout).await;
                Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    options.timeout_error
                ))
            }
        )
        .await
    }

    #[cfg(test)]
    pub(crate) fn writer(&self) -> &W {
        self._stream.writer()
    }

    #[cfg(test)]
    pub(crate) async fn write_until(
        &mut self,
        value: Value,
        deadline: std::time::Instant
    ) -> io::Result<()> {
        self._stream.write_value_until(&value, deadline).await
    }
}

pub(crate) fn next_id(request: &mut u32, label: &str) -> io::Result<u32> {
    *request = request
        .checked_add(1)
        .ok_or_else(|| io::Error::other(format!("{label} request ID space exhausted.")))?;
    Ok(*request)
}

pub(crate) fn is_remote_error(error: &io::Error) -> bool {
    error
        .get_ref()
        .is_some_and(|inner| inner.is::<JsonRpcError>())
}

fn _parse_versioned_error(error: Value, label: &str) -> io::Result<JsonRpcError> {
    match error {
        Value::String(text) => {
            let trimmed = text.trim();
            Ok(JsonRpcError {
                code: -32000,
                message: if trimmed.is_empty() {
                    format!("{label} RPC error.")
                } else {
                    trimmed.to_owned()
                },
                data: None
            })
        }
        Value::Object(mut map) => {
            let code = match map.get("code") {
                Some(value) => value
                    .as_i64()
                    .ok_or_else(|| _invalid(format!("Invalid {label} RPC error code.")))?,
                None => -32000
            };
            let message = map
                .get("message")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("{label} RPC error."));
            let data = map.remove("data").filter(|data| !data.is_null());
            Ok(JsonRpcError {
                code,
                message,
                data
            })
        }
        _ => Err(_invalid(format!("Invalid {label} RPC error payload.")))
    }
}

fn _invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
