//! The local socket between the running app, the command line and the
//! settings window. One JSON request per line, one JSON response per line.

use std::io::{self, BufRead, BufReader, Write};
use std::time::Duration;

use fidget_core::{Mode, Status};
use interprocess::local_socket::{GenericNamespaced, ListenerOptions, Stream, prelude::*};
use serde::{Deserialize, Serialize};

use crate::paths;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Request {
    On {
        length: Option<String>,
        mode: Option<Mode>,
    },
    Off,
    Toggle,
    Status,
    /// The settings file changed; read it again.
    Reload,
    OpenSettings,
    /// Show the system prompt for the pointer permission.
    AskPermission,
    /// Check for an update and install it if there is one.
    Update,
    Quit,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Response {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    /// Why the pointer can't be moved, if it can't.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission: Option<String>,
    #[serde(default)]
    pub version: String,
}

impl Response {
    pub fn ok() -> Self {
        Response {
            ok: true,
            version: env!("CARGO_PKG_VERSION").into(),
            ..Default::default()
        }
    }
    pub fn error(e: impl Into<String>) -> Self {
        Response {
            ok: false,
            error: Some(e.into()),
            version: env!("CARGO_PKG_VERSION").into(),
            ..Default::default()
        }
    }
}

fn name() -> io::Result<interprocess::local_socket::Name<'static>> {
    paths::socket_name()
        .to_ns_name::<GenericNamespaced>()
        .map(|n| n.into_owned())
}

/// Sends one request to the running app.
pub fn send(req: &Request) -> io::Result<Response> {
    let conn = Stream::connect(name()?)?;
    let _ = conn.set_recv_timeout(Some(Duration::from_secs(5)));
    let mut conn = BufReader::new(conn);
    let mut line = serde_json::to_string(req).map_err(io::Error::other)?;
    line.push('\n');
    conn.get_mut().write_all(line.as_bytes())?;
    let mut answer = String::new();
    conn.read_line(&mut answer)?;
    serde_json::from_str(&answer).map_err(io::Error::other)
}

/// True if another copy of Fidget is running and answering.
pub fn running() -> bool {
    send(&Request::Status).is_ok_and(|r| r.ok)
}

/// Listens for requests on a background thread.
pub fn serve<F>(handler: F) -> io::Result<()>
where
    F: Fn(Request) -> Response + Send + 'static,
{
    let listener = ListenerOptions::new()
        .name(name()?)
        .try_overwrite(true)
        .create_sync()?;
    std::thread::Builder::new()
        .name("ipc".into())
        .spawn(move || {
            for conn in listener.incoming() {
                let Ok(conn) = conn else { continue };
                let mut conn = BufReader::new(conn);
                let mut line = String::new();
                if conn.read_line(&mut line).is_err() {
                    continue;
                }
                let resp = match serde_json::from_str::<Request>(&line) {
                    Ok(req) => handler(req),
                    Err(e) => Response::error(format!("bad request: {e}")),
                };
                let mut out = serde_json::to_string(&resp).unwrap_or_default();
                out.push('\n');
                let _ = conn.get_mut().write_all(out.as_bytes());
            }
        })?;
    Ok(())
}
