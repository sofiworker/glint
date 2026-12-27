# /// script
# requires-python = ">=3.10"
# dependencies = ["pillow==13.0.0", "resvg-py==0.6.0"]
# ///
"""Regenerate Glint desktop icons with uv run scripts/icons.py."""

from io import BytesIO
from pathlib import Path

from PIL import Image
from resvg_py import svg_to_bytes

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "crates/glint-app/assets"
SOURCE = ROOT / ".github/assets/brand/mark.svg"

ASSETS.mkdir(parents=True, exist_ok=True)
icon = Image.open(BytesIO(svg_to_bytes(svg_path=str(SOURCE)))).convert("RGBA")
icon.save(ASSETS / "icon.png", optimize=True)
icon.resize((64, 64), Image.Resampling.LANCZOS).save(ASSETS / "window.png")
sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
icon.save(ASSETS / "glint.ico", sizes=[(size, size) for size in sizes])
