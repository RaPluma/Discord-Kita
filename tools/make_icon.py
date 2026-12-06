#!/usr/bin/env python3
"""Build the launcher icon from a square illustration.

Usage: python make_icon.py <art.jpg|png> <out_dir>

The artwork is centre-cropped to a square, scaled to 512px and masked with a
rounded-rectangle (Windows 11 app-icon shape). The mask is generated here
because it needs a per-pixel distance field; resampling and ICO packing are
handed to ffmpeg, which is faster and produces smaller PNG-compressed frames.
"""
import math
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from png_io import write_png  # noqa: E402

FFMPEG = r"C:\Program Files\ffmpeg\bin\ffmpeg.exe"
SIZES = (16, 24, 32, 48, 64, 128, 256)
BASE_SIZE = 512
# Corner radius as a fraction of the side, matching the Windows 11 icon shape.
CORNER = 0.22


def clamp(v, lo=0.0, hi=1.0):
    return lo if v < lo else hi if v > hi else v


def rounded_mask(size):
    """RGBA bytes: opaque white inside a rounded square, transparent outside."""
    out = bytearray(size * size * 4)
    half = size / 2.0
    r = size * CORNER
    for y in range(size):
        for x in range(size):
            qx = abs(x + 0.5 - half) - (half - r)
            qy = abs(y + 0.5 - half) - (half - r)
            outside = math.hypot(max(qx, 0.0), max(qy, 0.0))
            inside = min(max(qx, qy), 0.0)
            d = outside + inside - r
            i = (y * size + x) * 4
            out[i] = out[i + 1] = out[i + 2] = 255
            out[i + 3] = int(clamp(0.5 - d) * 255)
    return bytes(out)


def run_ffmpeg(args):
    result = subprocess.run([FFMPEG, "-hide_banner", "-loglevel", "error", "-y"] + args,
                            capture_output=True, text=True)
    if result.returncode != 0:
        raise SystemExit(f"ffmpeg failed: {result.stderr.strip()}")


def main():
    if len(sys.argv) < 3:
        raise SystemExit(__doc__)
    src, out_dir = sys.argv[1], sys.argv[2]
    os.makedirs(out_dir, exist_ok=True)

    mask_png = os.path.join(out_dir, "_mask.png")
    write_png(mask_png, BASE_SIZE, BASE_SIZE, rounded_mask(BASE_SIZE))

    base_png = os.path.join(out_dir, "icon_512.png")
    # Centre-crop to a square first so a non-square source is not stretched.
    crop = "crop=min(iw\\,ih):min(iw\\,ih)"
    graph = (
        f"[0:v]{crop},scale={BASE_SIZE}:{BASE_SIZE}:"
        "flags=lanczos+accurate_rnd+full_chroma_int,format=rgba[a];"
        "[a][1:v]alphamerge[o]"
    )
    run_ffmpeg(["-i", src, "-i", mask_png, "-filter_complex", graph,
                "-map", "[o]", "-frames:v", "1", base_png])
    os.remove(mask_png)
    print(f"  wrote {base_png}")

    # Downscale with ffmpeg (lanczos), one output per icon size.
    splits = "".join(f"[s{i}]" for i in range(len(SIZES)))
    chain = ";".join(
        f"[s{i}]scale={n}:{n}:flags=lanczos+accurate_rnd+full_chroma_int[o{i}]"
        for i, n in enumerate(SIZES)
    )
    graph = f"[0:v]format=rgba,split={len(SIZES)}{splits};{chain}"
    args = ["-i", base_png, "-filter_complex", graph]
    for i, n in enumerate(SIZES):
        args += ["-map", f"[o{i}]", os.path.join(out_dir, f"icon_{n}.png")]
    run_ffmpeg(args)
    for n in SIZES:
        print(f"  wrote icon_{n}.png")

    # Pack the ICO; -c:v png keeps the 256px frame compressed.
    ico = os.path.join(out_dir, "phoenix-proxy.ico")
    args = []
    for n in SIZES:
        args += ["-i", os.path.join(out_dir, f"icon_{n}.png")]
    for i in range(len(SIZES)):
        args += ["-map", f"{i}:v"]
    args += ["-c:v", "png", ico]
    run_ffmpeg(args)
    print(f"  wrote {ico} ({os.path.getsize(ico)} bytes)")


if __name__ == "__main__":
    main()
