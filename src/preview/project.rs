//! What the project is, and whether its Metro answers. Metro is the server
//! that hands a React Native app its code.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

use serde_json::Value;

/// The port Metro takes when nothing says otherwise.
pub const PORT: u16 = 8081;
const WITHIN: Duration = Duration::from_millis(800);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Expo,
    ReactNative,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub kind: Kind,
    /// The port its scripts name, or Metro's own.
    pub port: u16,
    /// It has React Native Web, so there is a version for a browser.
    pub web: bool,
}

impl Project {
    pub fn address(&self) -> String {
        format!("localhost:{}", self.port)
    }

    /// Where the version for a browser is. Expo serves it from Metro. A
    /// project without Expo has a server of its own, at an address only
    /// its author knows.
    pub fn web_address(&self) -> Option<String> {
        (self.web && self.kind == Kind::Expo).then(|| format!("http://{}", self.address()))
    }
}

/// Reads a `package.json`. None when it names neither Expo nor React Native.
pub fn read(package: &str) -> Option<Project> {
    let package: Value = serde_json::from_str(package).ok()?;
    let has = |name: &str| {
        ["dependencies", "devDependencies"].iter().any(|group| {
            package
                .get(group)
                .is_some_and(|group| group.get(name).is_some())
        })
    };
    let kind = match (has("expo"), has("react-native")) {
        (true, _) => Kind::Expo,
        (false, true) => Kind::ReactNative,
        (false, false) => return None,
    };
    let scripts = package.get("scripts").and_then(Value::as_object);
    let port = scripts
        .into_iter()
        .flat_map(|scripts| scripts.values())
        .filter_map(Value::as_str)
        .find_map(port_in);
    Some(Project {
        kind,
        port: port.unwrap_or(PORT),
        web: has("react-native-web"),
    })
}

/// The port a script starts Metro on, when the script says.
fn port_in(script: &str) -> Option<u16> {
    let after = ["expo start", "react-native start"]
        .iter()
        .find_map(|start| script.split_once(start))?
        .1;
    // Not into the next command of the script.
    let own = after.split(['&', ';', '|']).next()?;
    let mut words = own.split_whitespace();
    while let Some(word) = words.next() {
        if let Some(port) = word.strip_prefix("--port=") {
            return port.parse().ok();
        }
        if word == "--port" || word == "-p" {
            return words.next()?.parse().ok();
        }
    }
    None
}

pub fn of(folder: &Path) -> Option<Project> {
    read(&std::fs::read_to_string(folder.join("package.json")).ok()?)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metro {
    /// Nothing listens there.
    Silent,
    /// Something listens, and it is not Metro.
    Other,
    /// Metro for this project, or one that does not say whose it is.
    Ready,
    /// Metro for a project in another folder.
    Elsewhere,
}

/// Asks the one port, on this Mac only, with the request React Native's
/// own tools use to see whether Metro runs. It looks at no other port.
pub fn metro(port: u16, folder: &Path) -> Metro {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let Ok(mut stream) = TcpStream::connect_timeout(&address, WITHIN) else {
        return Metro::Silent;
    };
    let _ = stream.set_read_timeout(Some(WITHIN));
    let _ = stream.set_write_timeout(Some(WITHIN));
    let request =
        format!("GET /status HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: close\r\n\r\n");
    let mut said = Vec::new();
    if stream.write_all(request.as_bytes()).is_ok() {
        // A read that runs out of time keeps what came before it.
        let _ = stream.take(16 * 1024).read_to_end(&mut said);
    }
    answer(&String::from_utf8_lossy(&said), folder)
}

fn answer(said: &str, folder: &Path) -> Metro {
    if !said.contains("packager-status:running") {
        return Metro::Other;
    }
    let root = said.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("X-React-Native-Project-Root")
            .then(|| decoded(value.trim()))
    });
    match root {
        Some(root) if !same(Path::new(&root), folder) => Metro::Elsewhere,
        _ => Metro::Ready,
    }
}

fn same(a: &Path, b: &Path) -> bool {
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    real(a) == real(b)
}

/// Undoes `encodeURI`, which Metro writes its folder with.
fn decoded(value: &str) -> String {
    let mut bytes = Vec::with_capacity(value.len());
    let mut rest = value.as_bytes();
    while let Some((first, after)) = rest.split_first() {
        let hex = after.get(..2).and_then(|two| std::str::from_utf8(two).ok());
        match hex.and_then(|two| u8::from_str_radix(two, 16).ok()) {
            Some(byte) if *first == b'%' => {
                bytes.push(byte);
                rest = &after[2..];
            }
            _ => {
                bytes.push(*first);
                rest = after;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_json_says_what_the_project_is() {
        let expo = read(
            r#"{"scripts":{"test":"serve -p 3000","start":"expo start --port 8090 && echo -p 1"},
            "dependencies":{"expo":"1","react-native":"1","react-native-web":"1"}}"#,
        );
        let expo = expo.unwrap_or_else(|| panic!("not read"));
        assert_eq!((expo.kind, expo.port, expo.web), (Kind::Expo, 8090, true));
        assert_eq!(expo.web_address().as_deref(), Some("http://localhost:8090"));

        let bare =
            read(r#"{"dependencies":{"react-native":"1"},"scripts":{"a":"react-native start"}}"#);
        let bare = bare.unwrap_or_else(|| panic!("not read"));
        assert_eq!(
            (bare.kind, bare.port, bare.web_address()),
            (Kind::ReactNative, PORT, None)
        );
        assert_eq!(read(r#"{"dependencies":{"react":"1"}}"#), None);
        assert_eq!(read("not json"), None);
    }

    #[test]
    fn metro_is_known_by_its_answer_and_its_folder() {
        let folder = Path::new("/Users/demo/src/tide times");
        let said = |root: &str| {
            format!(
                "HTTP/1.1 200 OK\r\nX-React-Native-Project-Root: {root}\r\n\r\npackager-status:running"
            )
        };
        assert_eq!(
            answer(&said("/Users/demo/src/tide%20times"), folder),
            Metro::Ready
        );
        assert_eq!(
            answer(&said("/Users/demo/src/other"), folder),
            Metro::Elsewhere
        );
        assert_eq!(
            answer("HTTP/1.1 200 OK\r\n\r\npackager-status:running", folder),
            Metro::Ready
        );
        assert_eq!(
            answer("HTTP/1.1 404 Not Found\r\n\r\n", folder),
            Metro::Other
        );
    }

    #[test]
    fn an_empty_port_is_silent_and_a_server_there_is_heard() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0");
        let listener = listener.unwrap_or_else(|error| panic!("{error}"));
        let port = listener
            .local_addr()
            .map(|address| address.port())
            .unwrap_or(0);
        let server = std::thread::spawn(move || {
            if let Ok((mut socket, _)) = listener.accept() {
                let _ = socket.read(&mut [0; 512]);
                let _ = socket.write_all(b"HTTP/1.1 200 OK\r\n\r\npackager-status:running");
            }
        });
        assert_eq!(metro(port, Path::new("/")), Metro::Ready);
        let _ = server.join();
        // Nothing can listen on port 0. The port above is free again now,
        // and another test may already have it.
        assert_eq!(metro(0, Path::new("/")), Metro::Silent);
    }
}
