#!/usr/bin/env python3
"""Records the two videos on the website from the real app and terminal app.

Needs ffmpeg, a release build, and: pip install pillow pyte
Usage: python3 scripts/record.py [WORK_FOLDER]
"""

import csv
import fcntl
import os
import pty
import select
import shutil
import struct
import subprocess
import sys
import tempfile
import termios
import time
from pathlib import Path

import pyte
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
MEDIA = ROOT / "site" / "media"
FONTS = Path("/usr/share/fonts/truetype/dejavu")
FPS = 30


def pointer(image, x, y, carrying):
    """An ordinary arrow pointer, with the file it drags."""
    d = ImageDraw.Draw(image, "RGBA")
    if carrying:
        d.rounded_rectangle([x + 16, y + 18, x + 232, y + 82], 12, fill=(255, 255, 255, 245), outline=(91, 76, 240), width=3)
        d.rounded_rectangle([x + 30, y + 31, x + 62, y + 69], 5, fill=(91, 76, 240))
        d.text((x + 74, y + 38), "fractal.mp4", font=ImageFont.truetype(str(FONTS / "DejaVuSans.ttf"), 22), fill=(28, 30, 44))
    shape = [(0, 0), (0, 34), (9, 26), (15, 40), (22, 37), (16, 24), (27, 24)]
    d.polygon([(x + a, y + b) for a, b in shape], fill=(20, 20, 24), outline=(255, 255, 255), width=3)


def encode(pattern, out, filters):
    # Sizes are multiples of 16: some hardware video decoders fail on others.
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-framerate", str(FPS), "-i", str(pattern), "-vf", filters, "-c:v", "libx264", "-crf", "25",
         "-preset", "slow", "-pix_fmt", "yuv420p", "-movflags", "+faststart", "-an", str(out)],
        check=True,
    )


def record_app(work, clip):
    frames = work / "app"
    frames.mkdir(exist_ok=True)
    subprocess.run(
        ["cargo", "test", "record", "--", "--ignored"],
        cwd=ROOT, check=True, env={**os.environ, "DAB_FRAMES": str(frames), "DAB_CLIP": str(clip)},
    )
    starts = {}
    for n, (x, y, carrying, chapter) in enumerate(csv.reader(open(frames / "pointer.csv"))):
        image = Image.open(frames / f"raw-{n:04}.png").convert("RGB")
        pointer(image, float(x), float(y), carrying == "1")
        image.save(frames / f"f-{n:04}.png", compress_level=1)
        starts.setdefault(int(chapter), round(n / FPS, 2))
        if n == 90:
            image.save(MEDIA / "app.jpg", quality=86)
    encode(frames / "f-%04d.png", MEDIA / "app.mp4", "scale=880:960")
    print("app chapters", starts)


# The terminal

COLS, ROWS, CW, CH = 88, 26, 11, 23
# pyte gives named colours as names and the 256-colour ones, which ratatui sends, as hex.
COLOURS = {
    "default": (232, 222, 224),
    "000000": (10, 16, 12),  # black
    "cd0000": (255, 107, 122),  # red
    "00cd00": (78, 209, 127),  # green
    "7f7f7f": (74, 56, 62),  # dark grey
    "e5e5e5": (240, 232, 234),  # white
    "ffffff": (255, 255, 255),  # bright white
}
BACK = (18, 8, 11)


def draw_terminal(screen, fonts, mouse):
    image = Image.new("RGB", (COLS * CW + 32, ROWS * CH + 32), BACK)
    d = ImageDraw.Draw(image)
    for row in range(ROWS):
        for col in range(COLS):
            cell = screen.buffer[row][col]
            x, y = 16 + col * CW, 16 + row * CH
            if cell.bg != "default":
                d.rectangle([x, y, x + CW - 1, y + CH - 1], fill=COLOURS.get(cell.bg, BACK))
            if cell.data.strip():
                ink = COLOURS.get(cell.fg, COLOURS["default"])
                # Box drawing is stretched over the cell so that lines join up.
                if cell.data in "─│┌┐└┘":
                    cx, cy = x + CW // 2, y + CH // 2
                    left, right, up, down = (c in s for c, s in zip([cell.data] * 4, ["─┐┘", "─┌└", "│└┘", "│┌┐"]))
                    for on, end in ((left, (x, cy)), (right, (x + CW, cy)), (up, (cx, y)), (down, (cx, y + CH))):
                        if on:
                            d.line([(cx, cy), end], fill=(128, 102, 108), width=1)
                else:
                    d.text((x, y + 2), cell.data, font=fonts[cell.bold], fill=ink)
    pointer(image, mouse[0], mouse[1], False)
    return image


def record_terminal(work, clip):
    frames = work / "tui"
    frames.mkdir(exist_ok=True)
    fonts = {False: ImageFont.truetype(str(FONTS / "DejaVuSansMono.ttf"), 18),
             True: ImageFont.truetype(str(FONTS / "DejaVuSansMono-Bold.ttf"), 18)}
    pid, fd = pty.fork()
    if pid == 0:
        os.chdir(clip.parent)
        os.execv(ROOT / "target/release/dab", ["dab"])
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, 0, 0))
    screen = pyte.Screen(COLS, ROWS)
    stream = pyte.ByteStream(screen)
    state = {"n": 0, "mouse": (800.0, 560.0)}
    starts = {}

    def read(seconds):
        end = time.time() + seconds
        while time.time() < end:
            if select.select([fd], [], [], max(0, end - time.time()))[0]:
                data = os.read(fd, 65536)
                if b"\x1b[6n" in data:
                    os.write(fd, b"\x1b[1;1R")
                stream.feed(data)

    def film(count):
        for _ in range(count):
            read(1 / FPS)
            draw_terminal(screen, fonts, state["mouse"]).save(frames / f"f-{state['n']:04}.png", compress_level=1)
            if state["n"] == 75:
                draw_terminal(screen, fonts, state["mouse"]).save(MEDIA / "tui.jpg", quality=88)
            state["n"] += 1

    def click(word):
        for row, line in enumerate(screen.display):
            col = line.find(word)
            if col >= 0:
                break
        else:
            raise SystemExit(f"not on screen: {word}\n" + "\n".join(screen.display))
        to = (16 + (col + len(word) / 2) * CW, 16 + (row + 0.5) * CH)
        fx, fy = state["mouse"]
        for i in range(1, 19):
            t = i / 18
            e = t * t * (3 - 2 * t)
            state["mouse"] = (fx + (to[0] - fx) * e, fy + (to[1] - fy) * e)
            film(1)
        film(6)
        c, r = col + len(word) // 2 + 1, row + 1
        os.write(fd, f"\x1b[<0;{c};{r}M\x1b[<0;{c};{r}m".encode())
        film(10)

    def chapter(number):
        starts[number] = round(state["n"] / FPS, 2)

    chapter(0)
    film(30)
    os.write(fd, f"\x1b[200~{clip.name}\x1b[201~".encode())  # what a dropped file sends
    film(30)
    chapter(1)
    click("Get audio")
    click("▶ Run")
    film(45)
    chapter(2)
    click("Make smaller")
    click("480p")
    click("▶ Run")
    for _ in range(900):
        film(1)
        if any("All done" in line and "small" in "".join(screen.display) for line in screen.display):
            break
    film(60)
    os.write(fd, b"\x1b")
    os.waitpid(pid, 0)
    encode(frames / "f-%04d.png", MEDIA / "tui.mp4", "pad=1008:640:(ow-iw)/2:(oh-ih)/2:color=0x12080b")
    print("terminal chapters", starts)


def main():
    work = Path(sys.argv[1] if len(sys.argv) > 1 else tempfile.mkdtemp()).resolve()
    clips = work / "clips"
    shutil.rmtree(clips, ignore_errors=True)
    clips.mkdir(parents=True)
    MEDIA.mkdir(parents=True, exist_ok=True)
    clip = clips / "fractal.mp4"
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", "mandelbrot=size=1920x1080:rate=30", "-f", "lavfi", "-i",
         "sine=frequency=330", "-t", "20", "-pix_fmt", "yuv420p", "-c:v", "libx264", "-preset", "veryfast",
         "-c:a", "aac", str(clip)],
        check=True,
    )
    record_app(work, clip)
    for f in clips.glob("fractal-*"):
        f.unlink()
    record_terminal(work, clip)


if __name__ == "__main__":
    main()
