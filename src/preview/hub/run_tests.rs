use super::*;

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
