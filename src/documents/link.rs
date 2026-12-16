//! Where a link in a rendered document leads.

use std::path::{Component, Path};

use crate::vault::markdown::decode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// A web or mail address, for the system's browser or mail program.
    Address(String),
    /// A page served on this Mac, such as a project's own dev server.
    LocalApp(String),
    /// A file or a folder, as a path from the document's root folder.
    /// Nothing has checked yet that it is there.
    File(String),
    /// A heading of the same document.
    Heading,
    /// A path that leads out of the root folder.
    Outside,
    /// Any other scheme. It is not opened, because a document can name a
    /// scheme that starts a program.
    Unknown,
}

/// Whether an address is served on this Mac: `http://localhost:3000`. A
/// name before an `@` is not a host, so `http://localhost@example.org` is
/// not one.
pub fn is_local_app(url: &str) -> bool {
    let url = url.to_ascii_lowercase();
    let Some(rest) = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
    else {
        return false;
    };
    let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or("");
    let host = match authority.strip_prefix('[') {
        Some(_) => authority.split_inclusive(']').next().unwrap_or(""),
        None => authority.split(':').next().unwrap_or(""),
    };
    !authority.contains('@')
        && (["localhost", "127.0.0.1", "[::1]"].contains(&host) || host.ends_with(".localhost"))
}

/// The scheme of a link, when it has one. A single letter is not a scheme
/// but could start a file's name, such as `a:b.md`.
fn scheme(url: &str) -> Option<&str> {
    let (scheme, _) = url.split_once(':')?;
    let known = |c: char| c.is_ascii_alphanumeric() || "+-.".contains(c);
    (scheme.len() > 1 && scheme.starts_with(|c: char| c.is_ascii_alphabetic()))
        .then_some(scheme)
        .filter(|scheme| scheme.chars().all(known))
}

/// Reads a link written in `document`, a path under `root`. A path that
/// starts with `/` is read from the root folder, as a code host reads it,
/// unless it already names a place inside that folder.
pub fn read(root: &Path, document: &str, url: &str) -> Link {
    let url = url.trim();
    if url.starts_with('#') {
        return Link::Heading;
    }
    let path = match scheme(url).map(str::to_ascii_lowercase).as_deref() {
        Some("http" | "https") if is_local_app(url) => return Link::LocalApp(url.to_string()),
        Some("http" | "https" | "mailto") => return Link::Address(url.to_string()),
        Some("file") => match url.split_once("://") {
            Some((_, path)) if path.starts_with('/') => path,
            _ => return Link::Unknown,
        },
        Some(_) => return Link::Unknown,
        None => url,
    };
    let path = decode(path.split(['#', '?']).next().unwrap_or(path));
    let written = Path::new(&path);
    let (mut parts, path) = match written.strip_prefix(root) {
        Ok(inside) => (Vec::new(), inside.to_path_buf()),
        Err(_) if url.starts_with("file:") => return Link::Outside,
        Err(_) if written.has_root() => (Vec::new(), written.to_path_buf()),
        Err(_) => {
            let folder = document.rsplit_once('/').map_or("", |(folder, _)| folder);
            let parts = folder.split('/').filter(|part| !part.is_empty());
            (parts.map(String::from).collect(), written.to_path_buf())
        }
    };
    for part in path.components() {
        match part {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            Component::ParentDir if parts.pop().is_none() => return Link::Outside,
            _ => {}
        }
    }
    Link::File(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(url: &str) -> Link {
        read(Path::new("/Users/demo/src/tides"), "docs/adr/0001.md", url)
    }

    fn file(path: &str) -> Link {
        Link::File(path.to_string())
    }

    #[test]
    fn a_path_is_read_from_the_documents_own_folder() {
        assert_eq!(of("0002.md"), file("docs/adr/0002.md"));
        assert_eq!(of("./0002.md#why"), file("docs/adr/0002.md"));
        assert_eq!(of("../My%20Plan.md"), file("docs/My Plan.md"));
        assert_eq!(of("../../README.md"), file("README.md"));
        assert_eq!(of("../.."), file(""));
        assert_eq!(of("/docs/PLAN.md"), file("docs/PLAN.md"));
        assert_eq!(of("/Users/demo/src/tides/PLAN.md"), file("PLAN.md"));
        assert_eq!(of("file:///Users/demo/src/tides/a.html"), file("a.html"));
        assert_eq!(of("#context"), Link::Heading);
    }

    #[test]
    fn a_path_that_climbs_out_is_refused() {
        assert_eq!(of("../../../other/PLAN.md"), Link::Outside);
        assert_eq!(of("..%2F..%2F..%2Fother.md"), Link::Outside);
        assert_eq!(of("file:///etc/hosts"), Link::Outside);
    }

    #[test]
    fn only_web_and_mail_addresses_leave_the_app() {
        for url in ["https://example.org/a", "mailto:demo@example.org"] {
            assert_eq!(of(url), Link::Address(url.to_string()));
        }
        for url in ["javascript:alert(1)", "demo-app://run?x=1", "file:a.md"] {
            assert_eq!(of(url), Link::Unknown, "{url}");
        }
    }

    #[test]
    fn a_local_app_is_told_by_its_host_alone() {
        for url in [
            "http://localhost:3000/tides",
            "HTTP://127.0.0.1",
            "https://[::1]:8443/",
            "http://tides.localhost:4000",
        ] {
            assert!(is_local_app(url), "{url}");
        }
        for url in [
            "http://localhost@example.org/",
            "http://localhost.example.org",
            "https://example.org/?to=localhost",
            "ftp://localhost",
        ] {
            assert!(!is_local_app(url), "{url}");
        }
    }
}
