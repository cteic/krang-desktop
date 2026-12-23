//! System web views as child views of the iced window: WKWebView on macOS,
//! WebKitGTK on Linux (X11 only), through `wry`.
//!
//! A child web view is a native view above iced's drawing surface. It is
//! moved to the bounds its pane reports each time they change, and hidden
//! when its tab is not shown or an overlay such as the command palette is
//! open, since nothing iced draws can appear above it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use iced::Rectangle;
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, WindowHandle,
};
use tokio::sync::mpsc::UnboundedSender;
use wry::dpi::{LogicalPosition, LogicalSize};
use wry::{NewWindowResponse, PageLoadEvent, Rect, WebView, WebViewBuilder};

use super::local;

#[derive(Debug, Clone)]
pub enum WebEvent {
    Loading {
        pane: u64,
        url: String,
    },
    Loaded {
        pane: u64,
        url: String,
    },
    Title {
        pane: u64,
        title: String,
    },
    /// The person clicked into the page.
    Focused(u64),
    /// A Cmd (or Super) shortcut pressed while the page had the keyboard.
    Shortcut {
        pane: u64,
        key: String,
        shift: bool,
        alt: bool,
    },
}

/// The iced window's native handles, taken once after it opens.
#[derive(Clone, Copy, Debug)]
pub struct ParentWindow {
    window: RawWindowHandle,
    display: RawDisplayHandle,
}

// SAFETY: the handles are plain pointers to the main window. They are only
// used from `update`, which iced runs on the main thread, and the window
// lives for as long as the app.
unsafe impl Send for ParentWindow {}

impl ParentWindow {
    pub fn from_window(window: &dyn iced::window::Window) -> Option<Self> {
        Some(Self {
            window: window.window_handle().ok()?.as_raw(),
            display: window.display_handle().ok()?.as_raw(),
        })
    }
}

impl HasWindowHandle for ParentWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // SAFETY: the window outlives every web view built on it (see above).
        Ok(unsafe { WindowHandle::borrow_raw(self.window) })
    }
}

impl HasDisplayHandle for ParentWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        // SAFETY: as for the window handle.
        Ok(unsafe { DisplayHandle::borrow_raw(self.display) })
    }
}

/// Reports clicks and Cmd shortcuts to the app. Copy, paste, cut, select
/// all and undo stay with the page.
const BRIDGE: &str = r#"(() => {
  const post = (message) => { try { window.ipc.postMessage(JSON.stringify(message)); } catch (_) {} };
  window.addEventListener('mousedown', () => post({ focus: true }), true);
  window.addEventListener('keydown', (event) => {
    if (!event.metaKey) return;
    if (['c', 'v', 'x', 'a', 'z'].includes(event.key.toLowerCase())) return;
    event.preventDefault();
    post({ key: event.key, shift: event.shiftKey, alt: event.altKey });
  }, true);
})();"#;

fn rect(bounds: Rectangle) -> Rect {
    Rect {
        position: LogicalPosition::new(f64::from(bounds.x), f64::from(bounds.y)).into(),
        size: LogicalSize::new(
            f64::from(bounds.width.max(1.0)),
            f64::from(bounds.height.max(1.0)),
        )
        .into(),
    }
}

/// Whether a page locked to `origin` may go to `url`: only to its own
/// origin, or to an empty page.
pub fn within(origin: &str, url: &str) -> bool {
    url == "about:blank"
        || url
            .strip_prefix(origin)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '?', '#']))
}

/// Whether a page may send the app a shortcut: a file from disk, a page
/// served on this Mac, or the empty page of a new pane. A page from the web
/// could send keys nobody pressed.
fn sends_shortcuts(page: &str) -> bool {
    page == "about:blank" || local::is_page(page) || crate::documents::link::is_local_app(page)
}

/// Reads a message from the bridge script of the page at `page`.
fn bridge_event(pane: u64, page: &str, body: &str) -> Option<WebEvent> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    if value.get("focus").is_some() {
        return Some(WebEvent::Focused(pane));
    }
    if !sends_shortcuts(page) {
        return None;
    }
    Some(WebEvent::Shortcut {
        pane,
        key: value.get("key")?.as_str()?.to_string(),
        shift: value
            .get("shift")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        alt: value
            .get("alt")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
    })
}

struct View {
    webview: WebView,
    /// What the pane's pages may read from disk.
    access: Arc<Mutex<local::Access>>,
    bounds: Option<Rectangle>,
    visible: bool,
}

pub struct WebHost {
    parent: Option<ParentWindow>,
    views: HashMap<u64, View>,
    sender: UnboundedSender<WebEvent>,
    /// The panes that were told to give the keyboard back.
    #[cfg(test)]
    pub blurred: std::cell::RefCell<Vec<u64>>,
}

impl WebHost {
    pub fn new(sender: UnboundedSender<WebEvent>) -> Self {
        Self {
            parent: None,
            views: HashMap::new(),
            sender,
            #[cfg(test)]
            blurred: std::cell::RefCell::default(),
        }
    }

    pub fn set_parent(&mut self, parent: ParentWindow) {
        #[cfg(target_os = "linux")]
        if gtk::init().is_err() {
            return;
        }
        self.parent = Some(parent);
    }

    pub fn is_ready(&self) -> bool {
        self.parent.is_some()
    }

    pub fn has(&self, pane: u64) -> bool {
        self.views.contains_key(&pane)
    }

    pub fn is_empty(&self) -> bool {
        self.views.is_empty()
    }

    /// Builds the web view for a pane, hidden until its bounds are known.
    pub fn create(&mut self, pane: u64, url: &str) -> Result<(), String> {
        let parent = self.parent.ok_or("the window is not ready")?;
        let (load, title, ipc) = (
            self.sender.clone(),
            self.sender.clone(),
            self.sender.clone(),
        );
        let access = Arc::new(Mutex::new(local::Access::opened(url)));
        let (asked, started) = (access.clone(), access.clone());
        let builder = WebViewBuilder::new()
            .with_visible(false)
            .with_bounds(rect(Rectangle::new(
                iced::Point::ORIGIN,
                iced::Size::new(1.0, 1.0),
            )))
            .with_initialization_script(BRIDGE)
            .with_custom_protocol(local::SCHEME.into(), move |_, request| {
                let access = asked.lock().map(|access| access.clone());
                local::serve(&request, &access.unwrap_or_default())
            })
            .with_on_page_load_handler(move |event, url| {
                let event = match event {
                    PageLoadEvent::Started => {
                        if let Ok(mut access) = started.lock() {
                            access.page_started(&url);
                        }
                        WebEvent::Loading { pane, url }
                    }
                    PageLoadEvent::Finished => WebEvent::Loaded { pane, url },
                };
                let _ = load.send(event);
            })
            .with_document_title_changed_handler(move |text| {
                let _ = title.send(WebEvent::Title { pane, title: text });
            })
            .with_ipc_handler(move |request| {
                let page = request.uri().to_string();
                if let Some(event) = bridge_event(pane, &page, request.body()) {
                    let _ = ipc.send(event);
                }
            });
        let builder = if url.is_empty() {
            builder.with_html("<!doctype html><title>New page</title>")
        } else {
            builder.with_url(url)
        };
        let webview = builder
            .build_as_child(&parent)
            .map_err(|error| error.to_string())?;
        self.views.insert(
            pane,
            View {
                webview,
                access,
                bounds: None,
                visible: false,
            },
        );
        Ok(())
    }

    /// Builds a web view for a pane whose page may go nowhere but `origin`:
    /// no other site, no new window, no download, no local file, and
    /// nothing kept on disk. Its address is not reported to the app, since
    /// it may hold a token.
    pub fn create_locked(&mut self, pane: u64, url: &str, origin: &str) -> Result<(), String> {
        let parent = self.parent.ok_or("the window is not ready")?;
        let ipc = self.sender.clone();
        let origin = origin.to_string();
        let webview = WebViewBuilder::new()
            .with_visible(false)
            .with_bounds(rect(Rectangle::new(
                iced::Point::ORIGIN,
                iced::Size::new(1.0, 1.0),
            )))
            .with_incognito(true)
            .with_initialization_script(BRIDGE)
            .with_navigation_handler(move |to| within(&origin, &to))
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_download_started_handler(|_, _| false)
            .with_ipc_handler(move |request| {
                let page = request.uri().to_string();
                if let Some(event) = bridge_event(pane, &page, request.body()) {
                    let _ = ipc.send(event);
                }
            })
            .with_url(url)
            .build_as_child(&parent)
            .map_err(|error| error.to_string())?;
        self.views.insert(
            pane,
            View {
                webview,
                access: Arc::default(),
                bounds: None,
                visible: false,
            },
        );
        Ok(())
    }

    pub fn close(&mut self, pane: u64) {
        self.views.remove(&pane);
    }

    pub fn set_bounds(&mut self, pane: u64, bounds: Rectangle) {
        if let Some(view) = self.views.get_mut(&pane)
            && view.bounds != Some(bounds)
        {
            view.bounds = Some(bounds);
            let _ = view.webview.set_bounds(rect(bounds));
        }
    }

    /// Shows exactly the panes in `shown` that have known bounds.
    pub fn show_only(&mut self, shown: &dyn Fn(u64) -> bool) {
        for (pane, view) in &mut self.views {
            let visible = shown(*pane) && view.bounds.is_some();
            if view.visible != visible {
                view.visible = visible;
                let _ = view.webview.set_visible(visible);
            }
        }
    }

    /// Loads an address the person or the app chose, and gives the pane
    /// that address's access to the disk.
    pub fn load(&self, pane: u64, url: &str) {
        if let Some(view) = self.views.get(&pane) {
            if let Ok(mut access) = view.access.lock() {
                *access = local::Access::opened(url);
            }
            let _ = view.webview.load_url(url);
        }
    }

    pub fn back(&self, pane: u64) {
        if let Some(view) = self.views.get(&pane) {
            let _ = view.webview.go_back();
        }
    }

    pub fn forward(&self, pane: u64) {
        if let Some(view) = self.views.get(&pane) {
            let _ = view.webview.go_forward();
        }
    }

    pub fn reload(&self, pane: u64) {
        if let Some(view) = self.views.get(&pane) {
            let _ = view.webview.reload();
        }
    }

    pub fn history(&self, pane: u64) -> (bool, bool) {
        self.views.get(&pane).map_or((false, false), |view| {
            (
                view.webview.can_go_back().unwrap_or(false),
                view.webview.can_go_forward().unwrap_or(false),
            )
        })
    }

    pub fn focus(&self, pane: u64) {
        if let Some(view) = self.views.get(&pane) {
            let _ = view.webview.focus();
        }
    }

    /// Gives the keyboard back to the iced view.
    pub fn blur(&self, pane: u64) {
        #[cfg(test)]
        self.blurred.borrow_mut().push(pane);
        if let Some(view) = self.views.get(&pane) {
            let _ = view.webview.focus_parent();
        }
    }

    pub fn run_script(&self, pane: u64, script: &str) {
        if let Some(view) = self.views.get(&pane) {
            let _ = view.webview.evaluate_script(script);
        }
    }
}

/// WebKitGTK needs the GTK main loop, which winit does not run. This hands
/// it the events that are waiting. macOS needs nothing: WKWebView runs on
/// the run loop winit already drives.
#[cfg(target_os = "linux")]
pub fn pump() {
    while gtk::events_pending() {
        gtk::main_iteration_do(false);
    }
}

#[cfg(not(target_os = "linux"))]
pub fn pump() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locked_page_stays_on_its_origin() {
        let origin = "http://127.0.0.1:3611";
        for url in [
            "http://127.0.0.1:3611",
            "http://127.0.0.1:3611/?token=abc",
            "http://127.0.0.1:3611/sim/stream",
            "about:blank",
        ] {
            assert!(within(origin, url), "{url}");
        }
        for url in [
            "https://example.org/",
            "http://127.0.0.1:36110/",
            "http://127.0.0.1:3611.example.org/",
            "http://localhost:3611/",
            "localfile://localhost/etc/hosts",
            "file:///etc/hosts",
            "javascript:alert(1)",
        ] {
            assert!(!within(origin, url), "{url}");
        }
    }

    #[test]
    fn reads_bridge_messages() {
        let page = "http://localhost:3000/";
        assert!(matches!(
            bridge_event(3, page, r#"{"focus":true}"#),
            Some(WebEvent::Focused(3))
        ));
        assert!(matches!(
            bridge_event(3, page, r#"{"key":"k","shift":true,"alt":false}"#),
            Some(WebEvent::Shortcut { pane: 3, ref key, shift: true, alt: false }) if key == "k"
        ));
        assert!(bridge_event(3, page, "junk").is_none());
    }

    #[test]
    fn only_a_local_page_sends_a_shortcut() {
        let shortcut = r#"{"key":"k","shift":false,"alt":false}"#;
        for page in [
            "about:blank",
            "localfile://localhost/Users/demo/site/index.html",
            "http://localhost:3000/tides",
            "http://127.0.0.1:3611/?token=abc",
        ] {
            assert!(bridge_event(3, page, shortcut).is_some(), "{page}");
        }
        for page in [
            "https://example.org/",
            "http://localhost@example.org/",
            "http://localhost.example.org/",
            "localfile://localhost.example.org/a.html",
            "data:text/html,hi",
            "",
        ] {
            assert!(bridge_event(3, page, shortcut).is_none(), "{page}");
            // A click into the page still gives its pane the keyboard.
            assert!(matches!(
                bridge_event(3, page, r#"{"focus":true}"#),
                Some(WebEvent::Focused(3))
            ));
        }
    }
}
