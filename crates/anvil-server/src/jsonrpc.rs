//! JSON-RPC 2.0, one message per line, as `xvp` speaks to `xvpd`.

use std::io::{self, BufRead, Read as _, Write};

use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

/// The longest message read: a report of a large project is a few MiB.
pub const MAX_MESSAGE: u64 = 256 * 1024 * 1024;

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

/// A response to the request `id`; `None` if the request couldn't be read.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Response {
    pub jsonrpc: V2,
    pub id: Option<u64>,
    #[serde(flatten)]
    pub outcome: Outcome,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Result(Value),
    Error(ErrorObject),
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
    let mut line = Vec::new();
    reader.take(MAX_MESSAGE).read_until(b'\n', &mut line)?;
    if line.is_empty() {
        return Ok(None);
    }
    if line.last() != Some(&b'\n') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "a message ended without a newline, or is over 256 MiB",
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
    fn another_version_is_refused() {
        let line = b"{\"jsonrpc\":\"1.0\",\"id\":1,\"method\":\"ping\"}\n";
        assert!(read::<Request<Call>>(&mut line.as_slice()).is_err());
    }
}
