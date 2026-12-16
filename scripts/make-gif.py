#!/usr/bin/env python3
"""Turn a recording into a GIF.

    scripts/make-gif.py <clip.mkv> <out.gif> [width] [hold-s]
    scripts/make-gif.py <frames-dir> <out.gif> [width] [hold-s] [first-ms] [last-ms]

A clip is what scripts/record-demos.sh keeps. A folder is what a
KRANG_SELFTEST_FRAMES run of any scenario wrote: each of its frames is shown
for the time between it and the next, so the GIF plays at the speed the app
ran. The last frame stays up for `hold-s` seconds (2.5 by default). Frames
that repeat the one before are dropped. Needs ffmpeg.
"""
import subprocess
import sys
import tempfile
from pathlib import Path


def listing(frames: Path, first: int, last: int) -> str:
    times = []
    for line in (frames / "frames.txt").read_text().splitlines():
        number, ms = line.split()
        if first <= int(ms) <= last:
            times.append((int(number), int(ms)))
    times.sort()
    if len(times) < 2:
        sys.exit("fewer than two frames in range")
    lines = []
    for (number, ms), (_, next_ms) in zip(times, times[1:]):
        lines.append(f"file '{(frames / f'frame-{number:05d}.bmp').resolve()}'")
        lines.append(f"duration {max(next_ms - ms, 20) / 1000:.3f}")
    last_file = (frames / f"frame-{times[-1][0]:05d}.bmp").resolve()
    lines += [f"file '{last_file}'", "duration 0.1", f"file '{last_file}'"]
    return "\n".join(lines) + "\n"


def main() -> None:
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    source, out = Path(sys.argv[1]), Path(sys.argv[2])
    rest = [float(word) for word in sys.argv[3:]]
    width, hold, first, last = rest + [1280, 2.5, 0, 10**9][len(rest):]

    with tempfile.TemporaryDirectory() as tmp:
        given, rate = ["-i", str(source)], ""
        if source.is_dir():
            names = Path(tmp) / "list.txt"
            names.write_text(listing(source, int(first), int(last)))
            given, rate = ["-f", "concat", "-safe", "0", "-i", str(names)], "fps=12,"
        # A pixel of text has few shades, so no dither: it would add grain
        # to flat colour and make every frame larger.
        filters = (
            f"{rate}scale={int(width)}:-1:flags=lanczos,mpdecimate=hi=200:lo=100:frac=0.0005,"
            "split[a][b];[a]palettegen=max_colors=200:stats_mode=full[p];"
            "[b][p]paletteuse=dither=none:diff_mode=rectangle"
        )
        subprocess.run(
            ["ffmpeg", "-y", "-loglevel", "error", *given, "-vf", filters,
             "-fps_mode", "vfr", "-final_delay", str(int(hold * 100)), str(out)],
            check=True,
        )
    length = subprocess.run(
        ["ffprobe", "-v", "error", "-show_entries", "format=duration",
         "-of", "csv=p=0", str(out)],
        check=True, capture_output=True, text=True,
    ).stdout.strip()
    print(f"{out} {out.stat().st_size // 1024} KB, {float(length):.1f} s")


main()
