# Touch on an iOS simulator: the plan

Status: chosen, not built. Tried on 16 December 2026 with
`expo-device-hub` 0.28.0, Xcode 27.0, Node 24 and a new iPhone 17 simulator on
iOS 27.0.

**Run Expo Device Hub beside the app and open its page in the web pane.** It
is free, MIT licensed, and works in the system web view that pane uses. It
runs on its own, so a project needs no change and no minimum Expo SDK.

## Measured

The Mac was heavily loaded, so an idle one should do better. The page was in
a plain system web view, not yet in Krang's pane.

| | H.264 | MJPEG, its default |
| --- | --- | --- |
| Tap to picture, median | 82 to 105 ms | 275 to 297 ms |
| Taps that landed | 40/40, 40/40, 37/40 | 30/30, 40/40, 38/40, 24/40 |
| Pictures a second | 23 | 24 |
| Its share of a core, moving | 9% | 54% |

- The 37 and the 24 came just after a start. The first taps can be lost.
- Five of five typed lines of 60 characters were exact in H.264. Each took 6
  to 8 seconds.
- After the simulator restarted, the picture came back and no tap landed. A
  restart of the hub fixed it. It is an
  [open issue](https://github.com/expo/expo-device-hub/issues/666).

## Rules for building it

1. Install the exact version into the app's own folder, with
   `--ignore-scripts`, and only when the person presses a button.
2. Always pass `--require-token`. Without it, a request that said it came from
   another website could tap the simulator.
3. Use `--transport h264`, never `webrtc`: that opened ports on the local
   network.
4. Never save the page's address. The token in it changes at each start.
5. Stop it with SIGTERM and wait. A killed hub leaves a setting behind in the
   simulator.
6. When the simulator restarts, restart the hub. Offer a button for it too.
7. With no Node, or on an Intel Mac, keep the picture-only pane and say why.

## The catch

It uses Apple's private frameworks, so a new Xcode can break it. It is before
version 1.0 and had 7 releases in 30 days, so the version stays pinned.

[serve-sim](https://github.com/EvanBacon/serve-sim) is the engine it grew from.
Its README says that on Xcode 27 typing needs Apple's own window in front, so
it was not chosen.

Not tried: an Expo app, Expo Go, a development build, Android, or hours of use.
