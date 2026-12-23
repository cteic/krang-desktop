//! The `localfile` scheme a web pane uses to show a file from disk, served
//! the way the current app serves it: the path keeps its slashes, so a
//! page's relative links to its own styles and images resolve, and each
//! page is sandboxed so its scripts cannot read other files.
//!
//! A pane reads only under the folder of the file the person opened in
//! it, and only while the page it shows is itself a local file. A page
//! from the web is given nothing, so it cannot ask which files are there.

use std::borrow::Cow;
use std::path::{Component, Path, PathBuf};

use wry::http::{Request, Response, StatusCode};

pub const SCHEME: &str = "localfile";
pub const ORIGIN: &str = "localfile://localhost";

const PAGE_POLICY: &str = "sandbox allow-scripts allow-forms allow-popups allow-downloads";
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

fn content_type(path: &Path) -> &'static str {
    let extension = path
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "pdf" => "application/pdf",
        "txt" | "md" | "log" | "toml" | "yaml" | "yml" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn encode_path(path: &Path) -> String {
    let mut out = String::new();
    for byte in path.to_string_lossy().bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'/' | b'~' => {
                out.push(char::from(byte))
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

pub fn url_for(path: &Path) -> Option<String> {
    path.is_absolute()
        .then(|| format!("{ORIGIN}{}", encode_path(path)))
}

pub fn path_of(url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix(ORIGIN)?;
    let path = rest.split(['?', '#']).next().unwrap_or(rest);
    Some(PathBuf::from(crate::vault::markdown::decode(path)))
}

/// Whether a page's address is a local file's.
pub fn is_page(url: &str) -> bool {
    url.strip_prefix(ORIGIN)
        .is_some_and(|rest| rest.starts_with('/'))
}

/// What one pane's pages may read from disk.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Access {
    /// The folder of the opened file, as it was written.
    written: Option<PathBuf>,
    /// The same folder with every link in its path followed.
    real: Option<PathBuf>,
    /// Whether the page the pane shows is a local file.
    page_is_local: bool,
}

impl Access {
    /// The access a pane has once the person opens `url` in it: the folder
    /// of a local file, and nothing for any other address.
    pub fn opened(url: &str) -> Self {
        let path = path_of(url).filter(|path| is_page(url) && path.is_absolute());
        let written = path.and_then(|path| {
            if path.is_dir() {
                Some(path)
            } else {
                path.parent().map(Path::to_path_buf)
            }
        });
        Self {
            real: written
                .as_deref()
                .and_then(|folder| std::fs::canonicalize(folder).ok()),
            page_is_local: written.is_some(),
            written,
        }
    }

    /// Takes the address of a page the pane began to load. An empty
    /// address says nothing, so it changes nothing.
    pub fn page_started(&mut self, url: &str) {
        if !url.is_empty() {
            self.page_is_local = is_page(url);
        }
    }

    /// The real file to read for a path that was asked for, or the status
    /// to refuse it with. A path outside the folder is refused before the
    /// disk is read, so the answer does not say whether the file is there.
    fn file(&self, path: &Path) -> Result<PathBuf, StatusCode> {
        let (Some(written), Some(real), true) = (&self.written, &self.real, self.page_is_local)
        else {
            return Err(StatusCode::FORBIDDEN);
        };
        let climbs = path
            .components()
            .any(|part| matches!(part, Component::ParentDir));
        if climbs || !(path.starts_with(written) || path.starts_with(real)) {
            return Err(StatusCode::FORBIDDEN);
        }
        let mut path = path.to_path_buf();
        if path.is_dir() {
            path.push("index.html");
        }
        let found = std::fs::canonicalize(&path).map_err(|_| StatusCode::NOT_FOUND)?;
        if found.starts_with(real) {
            Ok(found)
        } else {
            Err(StatusCode::FORBIDDEN)
        }
    }
}

fn respond(status: StatusCode, kind: &str, body: Vec<u8>) -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(status)
        .header("Content-Type", kind)
        .header("Content-Security-Policy", PAGE_POLICY)
        .header("X-Content-Type-Options", "nosniff")
        .body(Cow::<'static, [u8]>::Owned(body))
        .unwrap_or_else(|_| Response::new(Cow::Borrowed(&[][..])))
}

fn refuse(status: StatusCode, reason: &str) -> Response<Cow<'static, [u8]>> {
    respond(
        status,
        "text/plain; charset=utf-8",
        reason.as_bytes().to_vec(),
    )
}

pub fn serve(request: &Request<Vec<u8>>, access: &Access) -> Response<Cow<'static, [u8]>> {
    let uri = request.uri().to_string();
    let Some(path) = path_of(&uri) else {
        return refuse(StatusCode::BAD_REQUEST, "not a local file URL");
    };
    if !path.is_absolute() {
        return refuse(StatusCode::BAD_REQUEST, "the path is not absolute");
    }
    let path = match access.file(&path) {
        Ok(path) => path,
        Err(StatusCode::NOT_FOUND) => return refuse(StatusCode::NOT_FOUND, "no such file"),
        Err(status) => return refuse(status, "this page may not read that file"),
    };
    match std::fs::metadata(&path) {
        Ok(meta) if meta.len() > MAX_FILE_BYTES => refuse(
            StatusCode::PAYLOAD_TOO_LARGE,
            "the file is larger than 64 MiB",
        ),
        Ok(meta) if meta.is_file() => match std::fs::read(&path) {
            Ok(body) => respond(StatusCode::OK, content_type(&path), body),
            Err(error) => refuse(StatusCode::FORBIDDEN, &error.to_string()),
        },
        _ => refuse(StatusCode::NOT_FOUND, "no such file"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(url: &str, access: &Access) -> Response<Cow<'static, [u8]>> {
        let request = Request::builder()
            .uri(url)
            .body(Vec::new())
            .unwrap_or_default();
        serve(&request, access)
    }

    /// A folder with a page, and a second folder beside it.
    fn site(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("krang-local-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(dir.join("site/sub dir"));
        let _ = std::fs::create_dir_all(dir.join("other"));
        let _ = std::fs::write(dir.join("site/index.html"), "<h1>hi</h1>");
        let _ = std::fs::write(dir.join("site/sub dir/style.css"), "h1 {}");
        let _ = std::fs::write(dir.join("other/secret.js"), "secret");
        dir
    }

    fn url(path: &Path) -> String {
        url_for(path).unwrap_or_default()
    }

    #[test]
    fn serves_a_file_with_its_type_and_the_sandbox() {
        let dir = site("serve");
        let page = url(&dir.join("site/index.html"));
        let access = Access::opened(&page);
        let response = get(&page, &access);
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers()["Content-Type"],
            "text/html; charset=utf-8"
        );
        assert!(
            response.headers()["Content-Security-Policy"]
                .to_str()
                .is_ok_and(|policy| policy.starts_with("sandbox"))
        );
        assert_eq!(response.body().as_ref(), b"<h1>hi</h1>");
        // A folder serves its index.
        assert_eq!(
            get(&url(&dir.join("site")), &access).status(),
            StatusCode::OK
        );
        // A page reads what lies under its own folder.
        let style = get(&url(&dir.join("site/sub dir/style.css")), &access);
        assert_eq!(style.status(), StatusCode::OK);
        assert_eq!(
            get(&url(&dir.join("site/none.html")), &access).status(),
            StatusCode::NOT_FOUND
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_folder_that_was_opened_is_its_own_root() {
        let dir = site("folder");
        let access = Access::opened(&url(&dir.join("site")));
        let page = get(&url(&dir.join("site/index.html")), &access);
        assert_eq!(page.status(), StatusCode::OK);
        let beside = get(&url(&dir.join("other/secret.js")), &access);
        assert_eq!(beside.status(), StatusCode::FORBIDDEN);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_outside_the_opened_folder_is_refused() {
        let dir = site("outside");
        let access = Access::opened(&url(&dir.join("site/index.html")));
        let secret = dir.join("other/secret.js");
        assert_eq!(get(&url(&secret), &access).status(), StatusCode::FORBIDDEN);
        // The answer is the same whether or not the file is there.
        let missing = get(&format!("{ORIGIN}/no/such/file.html"), &access);
        assert_eq!(missing.status(), StatusCode::FORBIDDEN);
        assert_eq!(
            get(&url(&dir.join("other/none.js")), &access).status(),
            StatusCode::FORBIDDEN
        );
        // Climbing out, written plainly or encoded.
        let site = url(&dir.join("site"));
        for climb in ["/../other/secret.js", "/%2E%2E/other/secret.js"] {
            let response = get(&format!("{site}{climb}"), &access);
            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{climb}");
        }
        // A folder whose name only starts the same is another folder.
        let _ = std::fs::create_dir_all(dir.join("site-two"));
        let _ = std::fs::write(dir.join("site-two/a.js"), "a");
        assert_eq!(
            get(&url(&dir.join("site-two/a.js")), &access).status(),
            StatusCode::FORBIDDEN
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_leads_out_of_the_folder_is_refused() {
        let dir = site("link");
        let access = Access::opened(&url(&dir.join("site/index.html")));
        let _ = std::os::unix::fs::symlink(dir.join("other/secret.js"), dir.join("site/out.js"));
        let _ = std::os::unix::fs::symlink(dir.join("site/index.html"), dir.join("site/in.html"));
        assert_eq!(
            get(&url(&dir.join("site/out.js")), &access).status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            get(&url(&dir.join("site/in.html")), &access).status(),
            StatusCode::OK
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_pane_that_opened_no_file_reads_nothing() {
        let dir = site("none");
        let page = url(&dir.join("site/index.html"));
        for opened in [
            "",
            "about:blank",
            "https://example.org/",
            "http://localhost:3000/",
            "localfile://localhost.example.org/tmp/a.html",
        ] {
            let access = Access::opened(opened);
            assert_eq!(
                get(&page, &access).status(),
                StatusCode::FORBIDDEN,
                "{opened}"
            );
        }
        assert_eq!(Access::default().file(&dir), Err(StatusCode::FORBIDDEN));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_page_from_the_web_reads_nothing_from_the_folder() {
        let dir = site("page");
        let page = url(&dir.join("site/index.html"));
        let mut access = Access::opened(&page);
        // The local page went to a site, which then asks for a file.
        access.page_started("https://example.org/");
        assert_eq!(get(&page, &access).status(), StatusCode::FORBIDDEN);
        // An empty address changes nothing.
        access.page_started("");
        assert_eq!(get(&page, &access).status(), StatusCode::FORBIDDEN);
        // Back on a local page, the folder can be read again.
        access.page_started(&page);
        assert_eq!(get(&page, &access).status(), StatusCode::OK);
        access.page_started("");
        assert_eq!(get(&page, &access).status(), StatusCode::OK);
        let _ = std::fs::remove_dir_all(dir);
    }
}
