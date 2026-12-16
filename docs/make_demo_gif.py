"""Generates docs/demo.gif (illustrative 10-second README banner).

This is an illustrative mock rendered with Pillow (no real desktop capture is
required to refresh the README banner). For an authentic screen recording,
replace docs/demo.gif with a 10 s capture recorded with ScreenToGif / Peek.
"""
from __future__ import annotations

import math
import os

from PIL import Image, ImageDraw, ImageFont

W, H = 720, 420
BG = (246, 247, 248)
CARD = (255, 255, 255)
PRIMARY = (47, 111, 107)
PRIMARY_SOFT = (207, 228, 225)
TEXT = (25, 34, 34)
MUTED = (110, 122, 122)
BORDER = (222, 229, 228)
GOLD = (201, 146, 46)


def font(size: int, bold: bool = False) -> ImageFont.FreeTypeFont:
    candidates = [
        r"C:\Windows\Fonts\msyhbd.ttc" if bold else r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\simhei.ttf",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc" if bold else "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    ]
    for path in candidates:
        if os.path.exists(path):
            try:
                return ImageFont.truetype(path, size)
            except OSError:
                continue
    return ImageFont.load_default()


def rounded(draw: ImageDraw.ImageDraw, box, radius: int, fill, outline=None):
    draw.rounded_rectangle(box, radius=radius, fill=fill, outline=outline or fill, width=1)


def base_frame() -> Image.Image:
    img = Image.new("RGB", (W, H), BG)
    d = ImageDraw.Draw(img)
    # Sidebar
    d.rectangle([0, 0, 168, H], fill=CARD)
    d.line([168, 0, 168, H], fill=BORDER)
    rounded(d, (16, 18, 46, 46), 8, PRIMARY)
    d.text((24, 22), "D", fill=(255, 255, 255), font=font(16, True))
    d.text((54, 18), "DevCleaner", fill=TEXT, font=font(14, True))
    d.text((54, 36), "开发者磁盘清理", fill=MUTED, font=font(9))
    items = ["磁盘选择", "开发包缓存", "历史安装包", "重复文件", "卸载残留", "编译链与驱动", "操作日志"]
    for i, item in enumerate(items):
        y = 66 + i * 30
        if i == 1:
            rounded(d, (8, y - 4, 160, y + 22), 7, PRIMARY_SOFT)
        d.text((24, y), item, fill=PRIMARY if i == 1 else MUTED, font=font(11, i == 1))
    d.text((22, H - 40), "♡ 支持项目", fill=MUTED, font=font(10))
    # Header
    d.rectangle([169, 0, W, 44], fill=CARD)
    d.line([168, 44, W, 44], fill=BORDER)
    d.text((188, 14), "开发包缓存", fill=TEXT, font=font(14, True))
    d.text((280, 18), "外部 JSON 规则驱动 · 优先执行工具原生命令", fill=MUTED, font=font(10))
    return img


def draw_toolbar(d: ImageDraw.ImageDraw, button: str):
    rounded(d, (188, 58, W - 18, 104), 10, CARD, BORDER)
    d.text((204, 72), "rules/*.json", fill=TEXT, font=font(12, True))
    d.text((204, 88), "uv / pip / conda / npm / cargo / HF / Ollama ...", fill=MUTED, font=font(9))
    rounded(d, (W - 126, 68, W - 30, 96), 8, PRIMARY)
    d.text((W - 112, 75), button, fill=(255, 255, 255), font=font(11, True))


def draw_rows(d: ImageDraw.ImageDraw, rows, y0=116, reveal_bytes=None):
    y = y0
    for name, desc, size, frac, checked in rows:
        rounded(d, (188, y, W - 18, y + 46), 9, CARD, BORDER)
        # checkbox
        rounded(d, (198, y + 15, 214, y + 31), 4, PRIMARY if checked else CARD, PRIMARY if checked else MUTED)
        if checked:
            d.line([(202, y + 23), (206, y + 27), (211, y + 19)], fill=(255, 255, 255), width=2)
        d.text((224, y + 8), name, fill=TEXT, font=font(11, True))
        d.text((224, y + 26), desc, fill=MUTED, font=font(8))
        # size bar
        bar_x, bar_w = 470, 110
        rounded(d, (bar_x, y + 19, bar_x + bar_w, y + 25), 3, (235, 240, 239))
        if reveal_bytes is None:
            rounded(d, (bar_x, y + 19, bar_x + max(6, int(bar_w * frac)), y + 25), 3, PRIMARY)
        d.text((W - 84, y + 13), size, fill=TEXT, font=font(11, True))
        y += 52


ROWS = [
    ("uv 缓存", "原生命令查询 · uv cache clean", "1.2 GB", 0.18, True),
    ("Conda 包缓存", "默认路径 · conda clean --all --yes", "8.4 GB", 0.78, True),
    ("npm 缓存", "原生命令查询 · npm cache clean --force", "5.8 GB", 0.58, True),
    ("MSVC 14.44 生成工具", "建议卸载旧版 · 体积 1.48 GB", "1.5 GB", 0.22, True),
    ("重复图片 / 文档", "三级漏斗 BLAKE3 · 每组保留第一个", "28.3 GB", 1.0, True),
]
TOTAL = 45.2


def scanning_frame(progress: float) -> Image.Image:
    img = base_frame()
    d = ImageDraw.Draw(img)
    draw_toolbar(d, "扫描中…")
    rounded(d, (188, 116, W - 18, 176), 10, CARD, BORDER)
    d.text((204, 126), "正在解析规则与统计缓存体积…", fill=PRIMARY, font=font(11, True))
    rounded(d, (204, 150, W - 36, 156), 3, (232, 238, 237))
    rounded(d, (204, 150, 204 + max(8, int((W - 240) * progress)), 156), 3, PRIMARY)
    d.text((204, 162), "C:\\Users\\you\\AppData\\Local\\conda\\conda\\pkgs", fill=MUTED, font=font(8))
    draw_rows(d, ROWS, y0=188, reveal_bytes=False)
    return img


def result_frame(count: int, freed: float, show_footer: bool) -> Image.Image:
    img = base_frame()
    d = ImageDraw.Draw(img)
    draw_toolbar(d, "重新扫描")
    draw_rows(d, ROWS[:count], y0=116)
    if show_footer:
        rounded(d, (188, H - 86, W - 18, H - 22), 10, CARD, BORDER)
        d.text((204, H - 76), f"本次为您释放了 {freed:.1f} GB 空间", fill=PRIMARY, font=font(13, True))
        d.text((204, H - 56), "已移入系统回收站，可在回收站还原；操作记录见「操作日志」", fill=MUTED, font=font(9))
        d.text((W - 100, H - 52), "♡ 支持项目", fill=GOLD, font=font(10, True))
    return img


def main():
    frames: list[Image.Image] = []
    durations: list[int] = []

    def add(frame: Image.Image, ms: int):
        frames.append(frame)
        durations.append(ms)

    add(result_frame(0, 0, False), 700)
    for step in range(1, 13):
        add(scanning_frame(step / 12), 240)
    add(scanning_frame(1.0), 450)
    for i in range(1, len(ROWS) + 1):
        freed = TOTAL * i / len(ROWS)
        add(result_frame(i, freed, i == len(ROWS)), 350)
    add(result_frame(len(ROWS), TOTAL, True), 3000)
    add(result_frame(len(ROWS), TOTAL, True), 400)

    out_path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "demo.gif")
    frames[0].save(
        out_path,
        save_all=True,
        append_images=frames[1:],
        duration=durations,
        loop=0,
        optimize=True,
    )
    total_ms = sum(durations)
    print(f"wrote {out_path} frames={len(frames)} duration_ms={total_ms} size={os.path.getsize(out_path)}")


if __name__ == "__main__":
    main()
