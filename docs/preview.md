# The preview pane

A running iOS simulator or Android emulator, live, beside the code. In an
Expo or React Native project, **Preview the app** in the left panel opens
it. Anywhere else, use **Add a preview pane** in the palette, or with `type = "preview"` in a
layout. `directory` names the project's folder.

| Dark | Light |
| ---- | ----- |
| ![A simulator in the preview pane, dark](../tests/visual/preview-ios-dark.png) | ![An emulator in the preview pane, light](../tests/visual/preview-android-light.png) |

## What works where

| | iOS simulator | Android emulator | Web version |
| - | - | - | - |
| Picture | Live, about 1 a second | Live, about 1.4 a second | The real page, in a web pane |
| Tap, drag, scroll | No. Use the simulator's window | Yes | Yes |
| Type | No | Yes, plain English letters, digits and signs | Yes |
| Back, Home, Enter, Delete | No | Yes | Not needed |
| Reload | Press r in Metro's terminal | A button, which presses R twice | Reload in the web pane |
| Developer menu | Press d in Metro's terminal | A button, which presses the menu key | Not offered |
| Start one that is off | Yes, when you press Start | Yes, when you press Start | Needs Metro |
| Ask about this screen | Yes | Yes | No |
| Needs | Xcode | Android's `platform-tools` and `emulator` | An Expo project with `react-native-web` |

Real phones are not listed. The pane never starts, stops or installs
anything unless you press a button.

On Android, Reload types R twice. With the cursor in a text box, the app
gets the two letters instead. The emulator's `input` command takes only
plain ASCII text, so the pane refuses anything else and says so.

## Why a simulator cannot be tapped here

`simctl` and `devicectl`, the tools that come with Xcode, have no command
that taps, scrolls or types (read in their help on Xcode 27.0). The tools
that can do it use Apple's private frameworks, or install a test driver on
the simulator. This app uses neither today. [The plan](ios-control.md) is to
run Expo Device Hub beside it. **Show its window** brings Xcode's own
simulator window to the front.

| Way | Gives | Costs |
| --- | ----- | ----- |
| `simctl io screenshot` | Picture, about half a second each | Nothing. In use here |
| `simctl io recordVideo` | A file, readable only after it stops | Cannot be live |
| ScreenCaptureKit | Picture at the screen's rate. Not measured | Screen Recording permission, a new crate, a visible window |
| [serve-sim](https://github.com/EvanBacon/serve-sim) | Its README claims 60 a second, with touch. Not run here | Node and an npm package, Apache-2.0. Uses private frameworks |
| [Expo Device Hub](https://expo.dev/blog/xcode-27-device-hub-expo-device-hub) | serve-sim and an Android one in a local web page. Not run here | An npm package, MIT. Expo SDK 57 or newer |
| [idb](https://github.com/facebook/idb) | Picture and touch. Not run here | A Homebrew install, MIT. Uses private frameworks |
| Maestro | Taps through XCTest, 1.4 s each when tried | Installs a driver on the simulator, Apache-2.0 |

serve-sim and Expo Device Hub show a local web page, so either could open in
a web pane with no change to this app.

## Metro and the project

The pane reads `package.json` in its folder. Expo or React Native there
makes it a project. The port is 8081, or the one after `--port` in a script.

It asks that one port on this Mac whether Metro answers, at `/status`, when
the pane opens and when you press **Look again**. It asks no other port.
React Native's own tools use the same address, but its documentation does
not describe it.

Metro has no documented way to reload an app or open its menu from outside.
Its terminal and the app share a socket that could, but that is not
documented, so it is not used.

**Open the web version** needs an Expo project with `react-native-web`, and
Metro answering for this folder. It is the app in a browser, not the native
one: native modules and layout can differ.

## Cost

A new picture is asked for soon after the last while the screen moves. A
still screen is asked less and less often, down to every 1.5 seconds, and
every 2 seconds while the window is behind another. Hiding the pane stops
it: in a check with the pane on a hidden tab, the tool was not run once.

Measured over 20 seconds on a busy Apple silicon Mac, in a release build:

| | New pictures a second | This app | The tools |
| - | - | - | - |
| iOS, moving | 1.00 | 2% of a core | 29% of a core |
| iOS, still | 0.05 | 0% | 21% |
| Android, moving | 1.40 | 4% | 4% |
| Android, still | 0.05 | 1% | 2% |

The tools' share leaves out the simulator and the emulator themselves. A
still screen was measured with a 1.2 second wait, which is now 1.5. Other
work was using the Mac, so an idle one should do better. Measure again with
a device of your own:

```sh
cargo run --release --example preview_rate -- ios <simulator id> 20
cargo run --release --example preview_rate -- android emulator-5554 20
```

## Privacy

- The picture is in memory while the pane is open. A simulator's picture
  passes through a file in `preview/` in the state folder, which only you
  can open and which is deleted as soon as it is read.
- Nothing is sent by itself. **Ask about this screen** keeps one picture in
  `attachments/` in the state folder and opens a read-only chat with the
  picture mentioned. It goes to the agent's provider when you press Send.
- A kept picture stays until you delete it.

## Trying it without a device

`KRANG_XCRUN_BIN`, `KRANG_ADB_BIN` and `KRANG_EMULATOR_BIN` name other
programs. `scripts/fake-xcrun`, `scripts/fake-adb` and
`scripts/fake-emulator` show a made-up app. `KRANG_FAKE_DEVICES=none` turns
the made-up devices off, `android` leaves only the emulator, and `bad` makes
the tools fail. `scripts/fake-metro <port> <folder>` answers as Metro does.
