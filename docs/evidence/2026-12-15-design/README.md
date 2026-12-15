# Type and finish, 2026-12-15

Why the text looked wrong, what changed, and the pictures that show it.
The rules that came out of this are in `docs/design-system.md`.

## The pictures

`before-*` is the app at commit `f266431`. `after-*` is this branch. Each
pair is the same scene, the same made-up data and the same size.

| Files | Size | What |
| --- | --- | --- |
| `before-<scene>-<theme>.png`, `after-…` | 1280x800, 1 pixel a point | `chat-turns`, `chat-empty`, `palette`, `work-issue`, `split` (a chat, a terminal and files) |
| `before-2x-<scene>-<theme>.png`, `after-2x-…` | 2560x1260, 2 pixels a point | `chat-turns`, `split`, drawn with `KRANG_SCALE=2` |
| `zoom-type-dark.png` | enlarged twice | the same lines four ways, top to bottom: before, the system font, Inter before bold was fixed, after |
| `tried-system-font-dark.png` | 1280x800 | the system font through the text stack |
| `tried-inter-without-bold-dark.png` | 1280x800 | Inter with no face for bold |
| `option-larger-split-dark.png` | 1280x800 | this branch with `KRANG_SCALE=1.15` |

The "before" at 2 pixels a point is the old style with the scale setting
added and nothing else.

## What was wrong, and the proof

| Cause | Proof | Kind |
| --- | --- | --- |
| The text font was Helvetica Neue, not the system font | `UI_FAMILIES` named it; the font database lists it | measured |
| "Strong" was drawn in Bold. Helvetica Neue has 400, 500 and 700 and no 600. The text stack needs an exact weight, so a request for 600 fell through to the nearest face, 700 | the face list of the font database; `zoom-type-dark.png` row 1 | measured |
| Ten text sizes: 11, 13, 14, 15, 16.5, 17, 18, 19, 20, 24. One is a half pixel | `size` in `src/style/mod.rs` at `f266431` | measured |
| Paragraphs at the line height of a label, 1.3 | iced's default; `before-chat-turns-dark.png` | measured |
| Outlines 1.5 pixels wide, so one sharp pixel and one grey one | `measure::OUTLINE`; any button in a `before-` picture | measured |
| The brightest colour in the window filled the widest bar and the chosen palette row | `before-split-dark.png`, `before-palette-dark.png` | judgement |
| Shortcuts spelled out in monospace: `Cmd+Shift+O` | `before-palette-dark.png` | judgement |

The screen this was judged on shows one pixel a point (5120x1440, not
Retina). So the 1280x800 pictures are what the owner sees, not a worse copy.
Text is drawn with greyscale antialiasing, hinting on, glyphs placed to a
quarter pixel across and a whole pixel down. None of that is a setting iced
offers, so nothing there changed.

## What changed

| Change | Reason | Kind |
| --- | --- | --- |
| Inter and JetBrains Mono carried in the app, three faces each | every weight asked for is a real face; the same on every Mac | measured: a test checks 400, 600, 700, upright and italic |
| Bold is drawn with the SemiBold face | two weights in a view instead of three | judgement |
| Six sizes: 11, 12, 13, 15, 17, 22 | 13 is the macOS body size; no half pixels | measured: ten sizes to six |
| Prose at 15 on a 24 pixel line; headings in the strong weight | reading text needs 1.4 to 1.6 | judgement, to a known norm |
| Outlines 1 pixel; every button an 8 pixel corner; largest radius 12 | sharp at one pixel a point; one shape for one kind of thing | measured (width), judgement (radii) |
| Focused status line tinted, not filled | the accent stays small; focus still shows three ways | contrast 12.3:1 dark, 14.2:1 light |
| Quiet outlines; the chosen palette row filled with the line colour | ink outlines were the loudest lines in the window | contrast 10.3:1 dark, 11.7:1 light |
| Shortcuts written with the Mac's signs | how every Mac app writes them | judgement |
| `KRANG_SCALE` | Retina pictures from a plain screen; a zoom | measured: 2560x1260 pictures |

Release binary: 25,386,608 bytes before, 27,492,720 after. The fonts are
2,099,664 of the difference.

## Tried, and worse

- **The system font.** The database lists SF Pro as one variable face named
  "System Font". Words sat too close ("312in·45out"), because the stack sets the
  weight but not the optical size. Bold came out in Menlo Bold.
- **Inter with Regular and SemiBold only.** Markdown bold asks for 700. With
  no exact face the stack left the family and drew Menlo Bold.
- **A 2x picture at 1280x800.** It needs 1600 pixels of height and the
  screen has 1440. The window was cut to 5120x1279. The 2x pairs are
  1280x630 points instead, and the kept pictures stay at one pixel a point.

## Not verified

- A real Retina screen. The 2x pictures are drawn at scale 2 on a plain one.
- Geist was not tried: the download failed.
- Italic and bold italic in a chat. The faces are registered and tested, but
  no scene shows them.
- Row heights, radii and selection colours of other apps. No screenshot was
  measured.
