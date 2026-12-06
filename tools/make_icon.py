#!/usr/bin/env python3
"""Render the launcher icon: a black disc with the Discord logo knocked out.

Usage: python make_icon.py <logo.png> <out_dir>

The source is treated as a pure silhouette: only its alpha channel is used, so
any colour in it is ignored. The logo is painted white rather than left
transparent, so it stays readable on a dark taskbar while looking identical on
a light one.

Geometry is done here because it needs per-pixel distance fields; resampling
and ICO packing are handed to ffmpeg, which is faster and produces smaller
PNG-compressed icon frames.
"""
import math
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from png_io import read_png, write_png  # noqa: E402

FFMPEG = r"C:\Program Files\ffmpeg\bin\ffmpeg.exe"
SIZES = (16, 24, 32, 48, 64, 128, 256)
BASE_SIZE = 512

DISC_RGB = (0, 0, 0)
LOGO_RGB = (255, 255, 255)
# Disc diameter as a fraction of the canvas; the rest stays transparent so the
# icon is not clipped by the frame.
DISC_FILL = 0.80


def clamp(v, lo=0.0, hi=1.0):
    return lo if v < lo else hi if v > hi else v


def bilinear(mask, w, h, x, y):
    x = clamp(x, 0.0, w - 1.0)
    y = clamp(y, 0.0, h - 1.0)
    x0, y0 = int(math.floor(x)), int(math.floor(y))
    fx, fy = x - x0, y - y0
    x1, y1 = min(w - 1, x0 + 1), min(h - 1, y0 + 1)
    return (
        mask[y0 * w + x0] * (1 - fx) * (1 - fy)
        + mask[y0 * w + x1] * fx * (1 - fy)
        + mask[y1 * w + x0] * (1 - fx) * fy
        + mask[y1 * w + x1] * fx * fy
    )


def load_mask(path):
    """Alpha channel of the source plus the bounding box of the shape."""
    w, h, px = read_png(path)
    mask = [px[i * 4 + 3] / 255.0 for i in range(w * h)]
    xs, ys = [], []
    for y in range(h):
        row = y * w
        for x in range(w):
            if mask[row + x] > 0.5:
                xs.append(x)
                ys.append(y)
    return mask, w, h, (min(xs), min(ys), max(xs), max(ys))


def resample(mask, sw, sh, box, size, center, target_w):
    """Map destination pixels back into the source box (dest -> source)."""
    bx0, by0, bx1, by1 = box
    bw, bh = bx1 - bx0 + 1, by1 - by0 + 1
    scale = target_w / bw
    target_h = bh * scale

    out = [0.0] * (size * size)
    cx, cy = center
    for y in range(size):
        dy = y + 0.5 - cy
        if abs(dy) > target_h / 2 + 1:
            continue
        for x in range(size):
            dx = x + 0.5 - cx
            if abs(dx) > target_w / 2 + 1:
                continue
            sx = bx0 + bw / 2 + dx / scale - 0.5
            sy = by0 + bh / 2 + dy / scale - 0.5
            out[y * size + x] = bilinear(mask, sw, sh, sx, sy)
    return out


def render(size, disc, disc_radius):
    """Black disc from the silhouette, logo area filled white."""
    out = bytearray(size * size * 4)
    center = size / 2.0
    inner = disc_radius - max(2.0, size * 0.006)

    for y in range(size):
        for x in range(size):
            i = (y * size + x) * 4
            d = math.hypot(x + 0.5 - center, y + 0.5 - center)
            a = disc[y * size + x]
            # Inside the disc the silhouette's holes are the logo.
            logo = clamp(inner - d + 0.5) * (1.0 - a) if d < inner else 0.0
            r = DISC_RGB[0] + (LOGO_RGB[0] - DISC_RGB[0]) * logo
            g = DISC_RGB[1] + (LOGO_RGB[1] - DISC_RGB[1]) * logo
            b = DISC_RGB[2] + (LOGO_RGB[2] - DISC_RGB[2]) * logo
            # Transparent pixels keep the disc colour so downscaling does not
            # bleed white into the antialiased edge.
            out[i] = int(r)
            out[i + 1] = int(g)
            out[i + 2] = int(b)
            out[i + 3] = int(clamp(a) * 255)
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

    mask, sw, sh, box = load_mask(src)
    print(f"logo source {sw}x{sh}, bbox x {box[0]}~{box[2]} y {box[1]}~{box[3]}")

    diameter = BASE_SIZE * DISC_FILL
    disc = resample(mask, sw, sh, box, BASE_SIZE, (BASE_SIZE / 2, BASE_SIZE / 2), diameter)
    base_png = os.path.join(out_dir, "icon_512.png")
    write_png(base_png, BASE_SIZE, BASE_SIZE, render(BASE_SIZE, disc, diameter / 2))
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
