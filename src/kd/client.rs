//! The asking side of the socket: one request, one answer.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use super::protocol::{
    Command, MAX_LINE_BYTES, PERMIT_ANSWER_WITHIN, Request, Response, decode_response, encode,
};

/// Longer than any wait the app does on the tool's behalf.
const TIMEOUT: Duration = Duration::from_secs(10);

/// Sends raw bytes and returns the answer line. The tests use it to send
/// what `kd` itself never would.
pub fn send(socket: &Path, line: &[u8]) -> Result<Response, String> {
    send_within(socket, line, TIMEOUT)
}

fn send_within(socket: &Path, line: &[u8], within: Duration) -> Result<Response, String> {
    let mut stream = UnixStream::connect(socket)
        .map_err(|error| format!("could not reach the app at {}: {error}", socket.display()))?;
    let _ = stream.set_read_timeout(Some(within));
    let _ = stream.set_write_timeout(Some(TIMEOUT));
    stream
        .write_all(line)
        .and_then(|()| stream.flush())
        // One request goes over a connection, so the sending half closes
        // and the app never waits for more.
        .and_then(|()| stream.shutdown(std::net::Shutdown::Write))
        .map_err(|error| format!("could not send the request: {error}"))?;
    let mut answer = Vec::new();
    BufReader::new(stream.take(MAX_LINE_BYTES as u64))
        .read_until(b'\n', &mut answer)
        .map_err(|error| format!("the app did not answer: {error}"))?;
    if answer.is_empty() {
        return Err(String::from(
            "the app closed the connection without an answer",
        ));
    }
    decode_response(&answer)
}

/// A permit request waits for a person, so its answer may take as long as
/// the app allows one, and a little more for the app to say so itself.
pub fn call(socket: &Path, request: &Request) -> Result<Response, String> {
    let within = match request.command {
        Command::Permit { .. } => PERMIT_ANSWER_WITHIN + TIMEOUT,
        _ => TIMEOUT,
    };
    send_within(socket, &encode(request)?, within)
}
