"""Smoke-test rendering geometry. This cannot establish visual quality."""
import io
from pathlib import Path
import sys

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "leafnote-theme-creator/scripts"))
import leaf

pairs = [("手记", "康奈尔"), ("浮光", "四方格"), ("夜海", "看板"), ("素笺", "周计划")]
for name, layout in pairs:
    style, assets, _ = leaf.compile_theme(leaf.EXAMPLES / (name + ".json"))
    template = leaf.ROOT / "assets/layouts" / (layout + ".leaflayout")
    for dpi in (96, 120, 144, 168, 192):
        data = leaf.preview(style, assets, "markdown", dpi, template)
        with Image.open(io.BytesIO(data)) as image:
            if image.size != (520*dpi//96, 360*dpi//96) or not image.getbbox():
                raise ValueError((name, layout, dpi))
print("20 previews OK")
