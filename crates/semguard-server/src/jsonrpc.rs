//! JSON-RPC 2.0, one message per line, as `xvp` speaks to `xvpd`.

use std::io::{self, BufRead, Read as _, Write};

use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use serde_json::value::RawValue;

/// Maximum incoming request size.
pub const MAX_MESSAGE: u64 = 256 * 1024 * 1024;

/// How much a connection buffers each way: a report of a large project in one write and a
/// few reads, where the kernel's 8 KiB on macOS would take hundreds of each, waiting for the
/// other end in between. The kernel may keep less.
pub const BUFFER: usize = 4 * 1024 * 1024;

/// Sizes `stream`'s buffers to [`BUFFER`].
///
/// # Errors
/// If the kernel refuses.
pub fn buffer(stream: &std::os::unix::net::UnixStream) -> io::Result<()> {
    let socket = socket2::SockRef::from(stream);
    socket.set_send_buffer_size(BUFFER)?;
    socket.set_recv_buffer_size(BUFFER)
}

/// The `"jsonrpc": "2.0"` every message has.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct V2;

impl Serialize for V2 {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str("2.0")
    }
}

impl<'de> Deserialize<'de> for V2 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let version = String::deserialize(deserializer)?;
        if version == "2.0" {
            Ok(Self)
        } else {
            Err(D::Error::custom(format!(
                "jsonrpc {version:?}, not \"2.0\""
            )))
        }
    }
}

/// A request: `call` is the method and its params.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request<C> {
    pub jsonrpc: V2,
    pub id: u64,
    #[serde(flatten)]
    pub call: C,
}

/// A notification from the server. Unlike a response it has no top-level request ID.
#[derive(Debug, Serialize)]
pub struct Notification<T> {
    pub jsonrpc: V2,
    pub method: &'static str,
    pub params: T,
}

/// A message from the server. A terminal response has an ID (or null if the request
/// couldn't be read). Its result is kept as written: a server writes what it serialized
/// once, and a client reads it straight into the type it asked for.
#[derive(Debug, Serialize, Deserialize)]
pub struct Response {
    pub jsonrpc: V2,
    pub id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Box<RawValue>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    result: Option<Box<RawValue>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    error: Option<ErrorObject>,
}

/// What a request came to.
#[derive(Debug)]
pub enum Outcome {
    /// Its result, as written.
    Result(Box<RawValue>),
    Error(ErrorObject),
}

impl Response {
    /// The response to `id` that answers `result`, as written.
    #[must_use]
    pub fn ok(id: Option<u64>, result: Box<RawValue>) -> Self {
        Self {
            jsonrpc: V2,
            id,
            method: None,
            params: None,
            result: Some(result),
            error: None,
        }
    }

    /// The response to `id` that answers `value`, serialized now.
    #[must_use]
    pub fn answering(id: Option<u64>, value: &impl Serialize) -> Self {
        match serde_json::value::to_raw_value(value) {
            Ok(result) => Self::ok(id, result),
            Err(err) => Self::failed(id, INTERNAL_ERROR, err.to_string(), Value::Null),
        }
    }

    /// The response to `id` that the request failed.
    #[must_use]
    pub fn failed(id: Option<u64>, code: i64, message: String, data: Value) -> Self {
        Self {
            jsonrpc: V2,
            id,
            method: None,
            params: None,
            result: None,
            error: Some(ErrorObject {
                code,
                message,
                data,
            }),
        }
    }

    /// What it says: an error if it has one, else its result (`null` if it has none, as
    /// serde writes `null` as no field at all).
    #[must_use]
    pub fn outcome(self) -> Outcome {
        match (self.error, self.result) {
            (Some(error), _) => Outcome::Error(error),
            (None, Some(result)) => Outcome::Result(result),
            (None, None) => {
                Outcome::Result(RawValue::from_string("null".to_owned()).expect("`null` is JSON"))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErrorObject {
    pub code: i64,
    pub message: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub data: Value,
}

/// The request isn't a request this server answers.
pub const INVALID_REQUEST: i64 = -32600;
/// The server failed answering it.
pub const INTERNAL_ERROR: i64 = -32603;

/// Reads one message, or `None` at the end of the stream.
///
/// # Errors
/// If the stream fails, or the line is too long or isn't the message expected.
pub fn read<T: DeserializeOwned>(reader: &mut impl BufRead) -> io::Result<Option<T>> {
    read_limited(reader, MAX_MESSAGE)
}

/// Read a daemon reply. The full Linux report alone exceeds 300 MiB.
///
/// # Errors
/// If the frame exceeds 512 MiB, is incomplete, or cannot be decoded.
pub fn read_response(reader: &mut impl BufRead) -> io::Result<Option<Response>> {
    read_limited(reader, 512 * 1024 * 1024)
}

fn read_limited<T: DeserializeOwned>(
    reader: &mut impl BufRead,
    limit: u64,
) -> io::Result<Option<T>> {
    let mut line = Vec::new();
    reader.take(limit).read_until(b'\n', &mut line)?;
    if line.is_empty() {
        return Ok(None);
    }
    if line.last() != Some(&b'\n') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("a message ended without a newline, or exceeds {limit} bytes"),
        ));
    }
    serde_json::from_slice(&line)
        .map(Some)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))
}

/// Writes one message, and flushes it.
///
/// # Errors
/// If the stream fails.
pub fn write(writer: &mut impl Write, message: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_vec(message).map_err(io::Error::other)?;
    line.push(b'\n');
    writer.write_all(&line)?;
    writer.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    #[serde(tag = "method", content = "params", rename_all = "snake_case")]
    enum Call {
        Ping,
        Echo { text: String },
    }

    #[test]
    fn requests_are_one_line_each_with_their_method_and_params() {
        let mut wire = Vec::new();
        for (id, call) in [(1, Call::Ping), (2, Call::Echo { text: "hi".into() })] {
            let request = Request {
                jsonrpc: V2,
                id,
                call,
            };
            write(&mut wire, &request).unwrap();
        }
        assert_eq!(
            String::from_utf8_lossy(&wire),
            "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n\
             {\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"echo\",\"params\":{\"text\":\"hi\"}}\n"
        );
        let mut reader = wire.as_slice();
        let first: Request<Call> = read(&mut reader).unwrap().unwrap();
        assert_eq!(first.call, Call::Ping);
        let second: Request<Call> = read(&mut reader).unwrap().unwrap();
        assert_eq!(second.call, Call::Echo { text: "hi".into() });
        assert!(read::<Request<Call>>(&mut reader).unwrap().is_none());
    }

    #[test]
    fn the_frame_limit_includes_the_newline() {
        assert_eq!(read_limited::<u8>(&mut &b"12\n"[..], 3).unwrap(), Some(12));
        assert!(read_limited::<u8>(&mut &b"12\n"[..], 2).is_err());
    }

    #[test]
    fn another_version_is_refused() {
        let line = b"{\"jsonrpc\":\"1.0\",\"id\":1,\"method\":\"ping\"}\n";
        assert!(read::<Request<Call>>(&mut line.as_slice()).is_err());
    }
}
