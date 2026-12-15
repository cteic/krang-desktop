#!/usr/bin/env python3
"""Turn the frames a KRANG_SELFTEST_FRAMES run wrote into a GIF.

    scripts/make-gif.py <frames-dir> <out.gif> [width] [first-ms] [last-ms] [hold-s]

Each frame is shown for the time between it and the next, so the GIF plays
at the speed the app ran, and the last one stays up for `hold-s`
seconds (2.5 by default). Needs ffmpeg.
"""
import subprocess
import sys
import tempfile
from pathlib import Path


def main() -> None:
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    frames = Path(sys.argv[1])
    out = Path(sys.argv[2])
    width = int(sys.argv[3]) if len(sys.argv) > 3 else 960
    first = int(sys.argv[4]) if len(sys.argv) > 4 else 0
    last = int(sys.argv[5]) if len(sys.argv) > 5 else 10**9
    hold = float(sys.argv[6]) if len(sys.argv) > 6 else 2.5

    times = []
    for line in (frames / "frames.txt").read_text().splitlines():
        number, ms = line.split()
        if first <= int(ms) <= last:
            times.append((int(number), int(ms)))
    times.sort()
    if len(times) < 2:
        sys.exit("fewer than two frames in range")

    with tempfile.TemporaryDirectory() as tmp:
        listing = Path(tmp) / "list.txt"
        lines = []
        for (number, ms), (_, next_ms) in zip(times, times[1:]):
            lines.append(f"file '{frames / f'frame-{number:05d}.bmp'}'")
            lines.append(f"duration {max(next_ms - ms, 20) / 1000:.3f}")
        last_file = frames / f"frame-{times[-1][0]:05d}.bmp"
        lines.append(f"file '{last_file}'")
        lines.append(f"duration {hold:.1f}")
        lines.append(f"file '{last_file}'")
        listing.write_text("\n".join(lines) + "\n")
        filters = f"fps=12,scale={width}:-1:flags=lanczos"
        subprocess.run(
            [
                "ffmpeg", "-y", "-loglevel", "error",
                "-f", "concat", "-safe", "0", "-i", str(listing),
                "-vf",
                f"{filters},split[a][b];[a]palettegen=max_colors=128[p];[b][p]paletteuse=dither=bayer:bayer_scale=4",
                str(out),
            ],
            check=True,
        )
    print(f"{out} {out.stat().st_size // 1024} KB, {len(times)} frames")


main()
