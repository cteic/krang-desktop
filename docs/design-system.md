# Design system

How Krang Desktop sets type, space and colour. Every value lives in
`src/style`. View code names a role (`size::META`, `style::secondary`) and
never a number or a colour. Change the look there, then run
`scripts/visual-check.sh` and read the pictures.

## Typefaces

| Role | Family | Faces carried | Licence |
| --- | --- | --- | --- |
| Text | Inter 4.1 | Regular 400, Italic 400, Medium 500, SemiBold 600 | SIL Open Font License, Version 1.1 |
| Data | JetBrains Mono 2.304 | Regular 400, Italic 400, SemiBold 600 | SIL Open Font License, Version 1.1 |
| Icons | Krang Icons, 40 glyphs cut from Lucide 0.469 | one | ISC |

The files and the licence texts are in `assets/fonts`. `style::installed`
loads them into the font database before the first frame. They add 2.4 MB to
the release binary.

Glyphs are drawn without hinting, the way macOS draws them: see
`vendor/README.md`. With it, 13 pixel letters came out taller and narrower
than designed on a screen with one pixel a point.

Three rules follow from how the text stack (cosmic-text 0.15) picks a face:

1. **Every weight asked for must be a face in the family.** A weight with no
   exact face leaves the family. Example: bold (700) in a family with only
   400 and 600 is drawn in Menlo Bold. So the SemiBold face is registered a
   second time as 700, and the Italic as 600 and 700.
2. **At most three weights.** 400 is for text, 500 for what is pressed (rows,
   tabs, buttons) and 600 for headings and Markdown bold. `ui()`,
   `ui_medium()` and `ui_strong()` are the only ways to get them.
3. **Do not use the system font.** The database lists SF Pro as one variable
   face named "System Font". The stack sets its weight but not its optical
   size, so 13 pixel text gets display spacing. See
   `docs/evidence/2026-12-15-design/tried-system-font-dark.png`.

Tracking (letter spacing) is not set anywhere. iced 0.14 has no way to ask
for it, although cosmic-text has one. Inter's text cut needs none from 11 to
17 pixels.

## Type scale

Six sizes, whole pixels only. A size off this list needs a reason written
next to it.

| Size | Token | Used for | Line height |
| --- | --- | --- | --- |
| 11 | `TAG` | a file's kind, the language of a code block | 1.3 |
| 12 | `META` | status lines, counts, shortcut hints, costs | 1.3 |
| 13 | `BODY`, `LABEL`, `MONO` | controls, rows, the rail, code, the terminal | 1.3, terminal 1.5 |
| 15 | `PROSE`, `HEADING`, `GLYPH` | what an agent wrote, what was asked, a third-level heading | 1.6 (24 px) |
| 17 | `QUERY`, `SUBTITLE` | the query of an overlay panel, a second-level heading | 1.35 |
| 22 | `TITLE` | a first-level heading, the name on an empty chat | 1.35 |

13 is the macOS body size and 10 its minimum (Apple HIG). Prose is larger
because it is read in paragraphs. A paragraph runs to at most 660 pixels
(`measure::READING`), about 85 characters at 15 pixels.

Hierarchy comes from colour first (`ink` against `muted`), then weight, then
size. Two things next to each other differ in one of the three, not all.

## Space, radii, lines

Spacing steps: 2, 4, 6, 8, 10, 14, 18, 22 (`space::XXS` to `HUGE`).

| Radius | Token | Used for |
| --- | --- | --- |
| 4 | `XS` | inline code |
| 6 | `S` | a row in a list, a quiet control |
| 8 | `M` | every button, an input, a well, a tab |
| 10 | `L` | a pane, a block of code |
| 12 | `XL` | an overlay panel, the message card, what was asked |

A thing inside another has the smaller radius. Lines are whole pixels:
`LINE` and `OUTLINE` are both 1. A 1.5 pixel line is one sharp pixel and one
grey one on a screen with one pixel a point.

## Colour

Tokens are in `tokens.rs`, one set for dark and one for light. Tests there
hold every text colour to 4.5:1 (WCAG 2 level AA) on each background it is
drawn on. Add a pair to the test when a style draws a new pair.

The Krang paint takes its colours from
[`@cteic/tokens`](https://www.npmjs.com/package/@cteic/tokens), so it names
the same roles as the design file. `design/themes.json` sets each role, and
`src/style/foundry_tokens.rs` is generated from it. To change a Krang colour,
edit the JSON, then run `scripts/tokens.sh` and commit both files. Never edit
the generated file by hand.

| Token | Foundry role |
| --- | --- |
| `bg`, `paper` | `bg`, `surface` |
| `ink`, `muted`, `line` | `text`, `textMuted`, `border` |
| `accent`, `accent_ink`, `accent_soft` | `primary`, `onPrimary`, `secondary` |
| `ok`, `ok_soft` | `successText`, `successBg` |
| `bad`, `bad_soft` | `dangerText` (and `errorText`), `dangerBg` |
| `wait` | `warningText` |

These stay in `tokens.rs`, with no Foundry role: `recess`, `scrim`,
`shadow`, the terminal selection and ANSI colours, the code block colours,
and the Midnight, Graphite and Clay paints.

| Role | Token | Rule |
| --- | --- | --- |
| Surfaces | `bg`, `recess`, `paper` | the window, an unfocused pane, the focused pane |
| Text | `ink`, `muted` | never `muted` on `line`: 4.26:1 in light |
| Lines | `line` | hairlines, and the fill of a selected row |
| Accent | `accent`, `accent_soft` | see below |
| State | `ok`, `bad`, `wait` and their soft fills | always with a shape or a word too |

**One accent, used small.** The accent marks a link, a running step, a
badge, the focused field's outline, the divider being dragged and the bar
beside the current pane in the rail. It never fills a wide surface. The
focused pane's status line, when other panes are beside it, is `accent_soft` with `ink` text (12.3:1 dark,
14.2:1 light). A selected row is `line` with `ink` text (10.3:1 dark,
11.7:1 light), in lists and in overlay panels alike.

**Calendar colours** are eight fixed hues in `src/style/calendar.rs`, a
darker shade for light themes and a lighter one for dark. An event is a
wash of its hue over `paper` with `ink` text and a solid edge of the hue.
[calendar.md](calendar.md) lists them.

Outlines of secondary buttons and overlay panels use a step between `line`
and `muted`, never `ink`. The one filled button on a surface is its main
action (`style::primary`).

## Shortcuts

`style::keys` writes a shortcut as macOS does: `Cmd+Shift+O` in the code
shows as the shift sign, the command sign and `O`, in the text font.

## Pictures

`scripts/visual-check.sh` draws its scenes at 1280x800, one pixel a
point. `KRANG_SCALE=2` draws two pixels a point for a Retina view. The window
size is counted in scaled points, so scale 2 needs a screen 1600 pixels tall
for the same scenes.

## What other apps do

"Stated" is written in the maker's documentation or source. "Bundle" is the
font file names inside the app on one Mac, read on 2026-12-15. No app window
or public screenshot was measured, so row heights, radii and selection
colours of these apps are unverified.

| App | Text face | Mono face | Sizes | Weights | Source |
| --- | --- | --- | --- | --- | --- |
| Apple HIG, macOS | SF Pro | SF Mono | body 13/16, callout 12/15, subheadline 11/14, title 3 15/20, title 2 17/22, title 1 22/26; minimum 10 | regular, emphasised as semibold or bold | stated [1] |
| Claude | Anthropic Sans, Anthropic Serif (own variable faces) | unverified | unverified | CSS declares 300 to 800 | bundle; stated [2] |
| ChatGPT for Mac | unverified (the bundle holds only Liberation Sans) | unverified | unverified | unverified | bundle |
| Linear | Inter, Inter Display for headings | unverified | unverified; accent limited, sidebar dimmed | unverified | stated [3] |
| Zed | IBM Plex Sans, UI 16 | Lilex, buffer 15, line height 1.618 | four UI sizes: 10, 12, 14, 16 | 400 and SemiBold | stated [4] |
| Raycast | Inter (Regular, Medium, SemiBold, Bold) | JetBrains Mono | unverified | four | bundle |
| Warp | unverified | Hack 13, line height 1.2 | unverified | normal | stated [5] |
| VS Code, which Cursor builds on | the system font, rules at 13 and 11 | Menlo 12, line height 1.5; explorer row 22 | unverified | normal | stated [6] |
| Ghostty | native chrome | JetBrains Mono 13 | unverified | unverified | stated [7] |

What this says: polished apps carry their own faces or use the system font
through the system's own text engine, keep to two to four weights and a
handful of sizes, and set dense chrome at 12 to 14 with reading text larger.

1. https://developer.apple.com/design/human-interface-guidelines/typography
2. https://support.claude.com/en/articles/8887527-customize-your-appearance-settings
3. https://linear.app/now/how-we-redesigned-the-linear-ui
4. https://github.com/zed-industries/zed/blob/main/assets/settings/default.json and `crates/ui/src/styles/typography.rs` in the same repository
5. https://docs.warp.dev/terminal/appearance/text-fonts-cursor
6. https://github.com/microsoft/vscode/blob/main/src/vs/editor/common/config/fontInfo.ts and `src/vs/workbench/browser/media/style.css` in the same repository
7. https://ghostty.org/docs/config/reference
