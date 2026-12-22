#!/usr/bin/env python3
"""Render an animated terminal replay of the recorded Anax session.

The text is the recorded transcript from `scripts/demo_e2e.sh`, revealed as a
typing animation and written as a looping GIF. Deterministic: no randomness.

Usage (Pillow is an ad-hoc dependency, per the repository convention):
  uv run --python 3.12 --with pillow python scripts/make_demo_gif.py
"""

import argparse
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

WIDTH, HEIGHT = 1200, 600
BACKGROUND = "#191813"
BAR = "#14130F"
INK = "#EDE9DD"
ACCENT = "#8FC3AE"
BRIGHT = "#F4F1E8"
FAINT = "#8D887B"
FONT_PATH = "/usr/share/fonts/TTF/JetBrainsMonoNerdFont-Regular.ttf"
FONT_SIZE = 20
LINE_HEIGHT = 34
LEFT, TOP = 36, 96
CHARS_PER_FRAME = 4
FPS = 12
HOLD_FRAMES = 18

LINES = [
    ("cmd", "$ anax assimilate --dataset arith.csv --image demo.anax"),
    ("out", "Committed(Method { expr: Add(Var(0), Var(1)), held_out_pass: 1.0 })"),
    ("cmd", "$ anax ask --image demo.anax --inputs 3,9"),
    ("hi", "12"),
    ("cmd", "$ mv arith.csv arith.csv.gone"),
    ("cmd", "$ anax ask --image demo.anax --inputs 7,8"),
    ("hi", "15"),
    ("ok", "PASS: the source is gone; the answers are not"),
]

COLORS = {"cmd": ACCENT, "out": INK, "hi": BRIGHT, "ok": ACCENT}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default="docs/images/demo.gif")
    args = ap.parse_args()

    font = ImageFont.truetype(FONT_PATH, FONT_SIZE)
    label_font = ImageFont.truetype(FONT_PATH, 15)

    # flatten the script into (char, line, column) with a running cursor
    stream = []
    for index, (kind, text) in enumerate(LINES):
        for column, char in enumerate(text):
            stream.append((char, index, column, kind))
        stream.append(("\n", index, len(text), kind))

    frames = []
    total = len(stream)
    reveal = list(range(0, total + CHARS_PER_FRAME, CHARS_PER_FRAME))
    for step in reveal:
        frame = Image.new("RGB", (WIDTH, HEIGHT), BACKGROUND)
        draw = ImageDraw.Draw(frame)
        draw.rectangle([0, 0, WIDTH, 52], fill=BAR)
        draw.text((LEFT, 17), "anax · recorded session · 2026-12-22", font=label_font, fill=ACCENT)
        for offset in range(min(step, total)):
            char, line, column, kind = stream[offset]
            if char == "\n":
                continue
            draw.text(
                (LEFT + column * 12, TOP + line * LINE_HEIGHT),
                char,
                font=font,
                fill=COLORS[kind],
            )
        # cursor at the current position, blinking
        if step < total:
            _, line, column, _ = stream[step]
            if (len(frames) // 6) % 2 == 0:
                x = LEFT + column * 12
                y = TOP + line * LINE_HEIGHT
                draw.rectangle([x, y, x + 11, y + 22], fill=ACCENT)
        frames.append(frame)
    last = frames[-1]
    frames.extend([last] * HOLD_FRAMES)

    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    frames[0].save(
        out,
        save_all=True,
        append_images=frames[1:],
        duration=int(1000 / FPS),
        loop=0,
        optimize=True,
    )
    # a still for review
    still = out.with_name("demo-still.png")
    frames[len(frames) // 2].save(still)
    print(f"wrote {out} ({len(frames)} frames, {FPS} fps) and {still}")


if __name__ == "__main__":
    main()
