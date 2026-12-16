# Top bar, themes and the dashboard: 16 December 2026

All pictures show made-up data. `scripts/visual-check.sh --update` draws the
`after` ones again at this commit. The `before` ones are the kept pictures of
commit 9a6c02b.

| Before | After | What changed |
| --- | --- | --- |
| `before-sidebar-*.png` | `after-project-*.png` | One long list of tabs became a tab for each project and a short list for the open one |
| `before-dashboard-*.png` | `after-dashboard-*.png` | One long page became filters, a list that can be ticked off, and the briefing beside it |
| `before-text.png` | `after-text.png` | Letters are no longer stretched to the pixel grid |

## Measured

- The text change: on a screen with one pixel a point, hinting moved 13 pixel
  letters to whole pixels, so they came out taller and narrower than drawn.
  The two pictures are the same scene with and without it.
- The first read of other apps' session records: 274 to 804 ms for 601 files
  and about 1.8 GB. The next reads: 24 to 25 ms. The files were probably in
  the system's memory already.

## Design opinion, not measured

- A tab for each project is easier to follow than one list.
- A medium weight on rows and buttons, and dimmer units beside figures, make
  the window look calmer.

## Added later the same day

`after-review-diff`, `after-review-post`, `after-command` and
`after-preview-android` had nothing like them before, so they have no
`before` picture.
