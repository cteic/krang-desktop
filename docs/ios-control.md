# Touch on an iOS simulator

Status: built. Tried on 16 December 2026 with `expo-device-hub` 0.28.0,
Xcode 27.0, Node 24 and a new iPhone 17 simulator on iOS 27.0.

**Control this simulator**, in the preview pane, runs Expo Device Hub beside
the app and shows its page where the picture was. On that page you tap,
drag, scroll and type on the simulator. **Back to the picture** stops it.
The hub is free and MIT licensed, and a project needs no change for it.

## What happens when you press it

1. The pane asks Node.js its version. With no Node.js, one older than 20,
   or an Intel Mac, it says so in one line and keeps the picture.
2. The first time, it asks before it installs anything. The question names
   the package and version, the size (about 80 MB), where from
   (registry.npmjs.org) and the folder (`device-hub/` in the state folder).
   **Install** runs, in that folder only:
   `npm install --ignore-scripts --save-exact expo-device-hub@0.28.0`
3. It starts the hub for this one simulator, waits for `/healthz`, reads the
   page's link from the hub's output, and checks that the hub listens on
   this Mac only. Then the page replaces the picture.

**Restart control** stops the hub and starts it again: use it when taps
stop landing. When the simulator shuts down, the hub stops. When it is
booted again, the hub starts again by itself.

## Rules it keeps

| Rule | How | Test |
| --- | --- | --- |
| Nothing installs or starts without a press | Only the buttons start it. The one exception: a simulator that restarts gets its hub back | `nothing_installs_or_starts_without_a_press` |
| The version is exact | `--save-exact expo-device-hub@0.28.0`, and the installed `package.json` is checked | `the_version_is_exact_and_no_script_runs` |
| A token, this Mac only, no WebRTC | Always `--require-token --host 127.0.0.1 --transport h264`. After the start, `lsof` lists what the hub's process group listens on, and anything beyond 127.0.0.1 stops it | `a_hub_that_listens_beyond_this_mac_is_stopped` |
| The token is never kept or shown | The page's address lives in memory only, and prints as `Address(hidden)`. Saved layouts keep the folder only. `kd panes` says `preview`. The web view keeps nothing on disk | `the_window_keeps_no_token_and_closing_the_pane_stops_the_hub` |
| A small environment | The hub and npm get `PATH`, `HOME`, `LANG`, `TMPDIR`, `DEVELOPER_DIR` and the hub's two state folders. npm gets the registry and an empty settings file, so the person's own npm token is not read | `the_stand_in_hub_starts_on_this_mac_with_a_small_environment` |
| SIGTERM, then a minute, then SIGKILL | A small shell process waits, so closing a pane or quitting never waits. It is used when the pane closes, the device changes, the app quits or the self-test ends | `stopping_returns_at_once_and_a_stubborn_hub_is_killed_after_the_wait` |
| A hub a crashed app left is ended | `running-hubs.json` in the state folder, kept with the agents' code in `src/chat/leftover.rs`, read at the next start | `a_hub_a_crashed_app_left_is_ended_at_the_next_start` |
| The page goes nowhere else | The web view allows only the hub's own origin: no other site, no new window, no download, no `localfile` page | `a_locked_page_stays_on_its_origin` |

A hub that dies, no network for the install, and a failed start each leave
the picture and say what happened in one line.

## Measured

Through the app's own pane, on 16 December 2026, on a heavily loaded Mac
(load average over 300). A script run by the app's self-test
(`KRANG_SELFTEST_SHOW=preview-control-drive`) sent pointer, wheel and key
events into the hub's page in the pane. A test page in Safari on the
simulator logged each touch and key, and `simctl io screenshot` showed the
result on the device.

| | Test page in Safari | A new Expo app in Expo Go (SDK 58) |
| --- | --- | --- |
| Taps that landed | 20/20 and 19/20 | 19/20 ("Tapped 19 times" on screen) |
| Tap to picture in the pane, median | 114 ms (94 to 371) | 229 ms (191 to 899) |
| Typing | `hello pane 123`, exact | `expo works`, exact |
| Scrolling | The page scrolled 1,341 points | Not shown: the keyboard covered the list |

- The picture was sampled every 100 ms at most, with the window behind
  others, so the true figure may be lower.
- Tap to device, from the pane's event to the test page's log, was about
  10 ms.
- The first tap after a start can be lost: one of twenty each time.
- The real install worked and put 80 MB in the folder. It was not timed.
- Stopping the hub with SIGTERM took 5 and 16 seconds in two checks. How
  long a start takes was not timed.
- In one of six starts the page said "Server disconnected" and showed no
  picture. **Restart control** is the way out. Not yet known why.

Expo Go's own "Open in Expo Go?" question on the simulator was answered by a
tap through the pane. Not tried: a development build, Android through the
hub, and hours of use.

## The catch

It uses Apple's private frameworks, so a new Xcode can break it. It is before
version 1.0 and had 7 releases in 30 days, so the version stays pinned.
After the simulator restarted, the picture came back and no tap landed. A
restart of the hub fixed it, which is why the pane restarts it. It is an
[open issue](https://github.com/expo/expo-device-hub/issues/666).

[serve-sim](https://github.com/EvanBacon/serve-sim) is the engine it grew from.
Its README says that on Xcode 27 typing needs Apple's own window in front, so
it was not chosen.

## Trying it without a simulator

`KRANG_NODE_BIN=scripts/fake-node` and `KRANG_NPM_BIN=scripts/fake-npm`
stand in for Node.js and npm. The stand-in npm installs a made-up hub, and
the stand-in Node.js runs `scripts/fake-device-hub` for it, which prints a
link and answers `/healthz` as the real one does. `fake-mode` in the hub's
folder makes it misbehave: `wide`, `die`, `stubborn`, `slow` or `late`, and
`offline` for npm.
