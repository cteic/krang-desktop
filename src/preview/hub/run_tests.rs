use super::*;
use std::path::PathBuf;

use crate::preview::hub::install;

fn script(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("scripts")
        .join(name)
}

/// A hub folder with the stand-in installed, behaving as `mode` says.
async fn installed(name: &str, mode: &str) -> Setup {
    let folder = std::env::temp_dir().join(format!("krang-hub-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let setup = Setup {
        node: Some(script("fake-node")),
        npm: Some(script("fake-npm")),
        folder,
        path: String::from("/usr/bin:/bin"),
        home: None,
    };
    assert_eq!(install::install(&setup).await, Ok(()));
    let _ = std::fs::write(setup.folder.join("fake-mode"), mode);
    setup
}

fn read(setup: &Setup, file: &str) -> String {
    std::fs::read_to_string(setup.folder.join(file)).unwrap_or_default()
}

fn group_runs(group: i32) -> bool {
    // SAFETY: signal 0 only asks.
    group > 1 && unsafe { libc::killpg(group, 0) == 0 }
}

async fn gone(group: i32, within: Duration) -> bool {
    let end = Instant::now() + within;
    while Instant::now() < end {
        if !group_runs(group) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

#[test]
fn the_link_is_read_at_127_0_0_1_and_the_address_is_never_printed() {
    let line = "  Local:   http://localhost:3611/?token=78fnyTdKIDHcgQ74kOdwaGRY";
    let page = link(line, 3611).unwrap_or_default();
    assert_eq!(
        page,
        "http://127.0.0.1:3611/?token=78fnyTdKIDHcgQ74kOdwaGRY"
    );
    assert_eq!(link(line, 3612), None, "another port is another hub");
    assert_eq!(
        link("  Local:   http://localhost:3611/?token=short", 3611),
        None
    );
    assert_eq!(link("  Local:   http://localhost:3611", 3611), None);
    let hub = Hub {
        group: 9,
        port: 3611,
        page: Address(page),
    };
    assert_eq!(hub.origin(), "http://127.0.0.1:3611");
    assert!(!format!("{hub:?}").contains("78fny"));
}

#[test]
fn always_the_token_this_mac_only_and_never_webrtc() {
    let args = args(Path::new("/demo/cli.mjs"), 3611, "DEMO-0001");
    let joined = args.join(" ");
    assert_eq!(
        joined,
        "/demo/cli.mjs --host 127.0.0.1 --port 3611 --platform ios --single-device DEMO-0001 --require-token --hide-sidebar --hide-boot-device --transport h264"
    );
    assert!(!joined.contains("webrtc"));
    assert!(!joined.contains("0.0.0.0"));
}

#[test]
fn only_loopback_listeners_pass() {
    let lsof = "p123\nf14\nn127.0.0.1:3611\nf15\nn127.0.0.1:3611->127.0.0.1:64842\nn[::1]:3612\n";
    assert!(outside(lsof).is_empty());
    let wide = "p123\nf14\nn*:3611\nf16\nn192.168.1.5:5000\n";
    assert_eq!(outside(wide), ["*:3611", "192.168.1.5:5000"]);
}

#[tokio::test]
async fn the_stand_in_hub_starts_on_this_mac_with_a_small_environment() {
    let setup = installed("start", "").await;
    let mut group = 0;
    let started = start(&setup, "DEMO-0001", |spawned| group = spawned).await;
    let Ok((hub, mut child)) = started else {
        panic!("{started:?}");
    };
    assert_eq!(group, hub.group);
    assert!(hub.page().starts_with(&format!("{}/?token=", hub.origin())));
    let told = read(&setup, "hub-told");
    assert!(told.contains("--require-token") && told.contains("--host 127.0.0.1"));
    assert!(told.contains("--transport h264") && !told.contains("webrtc"));
    // Only what the app chose, and the two the hub needs.
    for name in read(&setup, "hub-env").lines() {
        let allowed = [
            "PATH",
            "LANG",
            "HOME",
            "TMPDIR",
            "DEVELOPER_DIR",
            "EXPO_DEVICE_HUB_STATE_DIR",
            "SERVE_SIM_STATE_DIR",
            // Set by the shell the stand-in runs in, not by the app.
            "PWD",
            "SHLVL",
            "OLDPWD",
            "_",
            "__CF_USER_TEXT_ENCODING",
        ];
        assert!(allowed.contains(&name), "the hub was given {name}");
    }
    stop::stop(hub.group);
    assert!(gone(hub.group, Duration::from_secs(5)).await);
    let _ = child.wait().await;
    let _ = std::fs::remove_dir_all(&setup.folder);
}

#[tokio::test]
async fn a_hub_that_listens_beyond_this_mac_is_stopped() {
    let setup = installed("wide", "wide").await;
    let mut group = 0;
    let started = start(&setup, "DEMO-0001", |spawned| group = spawned).await;
    assert_eq!(
        started.as_ref().err().map(String::as_str),
        Some("The hub listened beyond this Mac, so it was stopped.")
    );
    assert!(gone(group, Duration::from_secs(5)).await);
    let _ = std::fs::remove_dir_all(&setup.folder);
}

#[tokio::test]
async fn nothing_starts_before_the_install() {
    let folder = std::env::temp_dir().join(format!("krang-hub-none-{}", std::process::id()));
    let setup = Setup {
        node: Some(script("fake-node")),
        npm: Some(script("fake-npm")),
        folder: folder.clone(),
        path: String::from("/usr/bin:/bin"),
        home: None,
    };
    let mut spawned = false;
    let started = start(&setup, "DEMO-0001", |_| spawned = true).await;
    assert!(started.is_err());
    assert!(!spawned);
    assert!(!folder.exists(), "nothing was written either");
}

#[tokio::test]
async fn a_hub_that_dies_is_seen_to_end() {
    let setup = installed("die", "die").await;
    let started = start(&setup, "DEMO-0001", |_| {}).await;
    let Ok((hub, mut child)) = started else {
        panic!("{started:?}");
    };
    let ended = tokio::time::timeout(Duration::from_secs(10), child.wait()).await;
    assert!(ended.is_ok_and(|status| status.is_ok_and(|status| !status.success())));
    assert!(gone(hub.group, Duration::from_secs(5)).await);
    let _ = std::fs::remove_dir_all(&setup.folder);
}
