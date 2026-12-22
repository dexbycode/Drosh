#!/usr/bin/env python3
"""Turn the UI icon manifest into ``DroshIcons.kt``.

Drosh no longer depends on a third-party Compose icon library. The glyphs come
from Gravity UI Icons (https://github.com/gravity-ui/icons, MIT), listed in
``tools/icons/ui_icons.txt``. The set uses a 16x16 grid and fill-based shapes.

The script fetches each icon from the Iconify API
(https://api.iconify.design), converts its SVG shapes to path strings, and
writes Compose ``ImageVector`` definitions into
``android/designsystem/src/main/kotlin/dev/drosh/designsystem/icons/DroshIcons.kt``.

Nothing here runs at build time. The generated Kotlin is committed, so the APK
build needs no network; run this script only when the manifest changes.

Usage
-----
    python3 tools/icons/fetch_ui_icons.py
"""

from __future__ import annotations

import json
import pathlib
import re
import sys
import urllib.request
import xml.etree.ElementTree as ElementTree

ROOT = pathlib.Path(__file__).resolve().parents[2]
MANIFEST = ROOT / "tools/icons/ui_icons.txt"
OUTPUT = ROOT / "android/designsystem/src/main/kotlin/dev/drosh/designsystem/icons/DroshIcons.kt"
API = "https://api.iconify.design/{prefix}.json"
HEADERS = {"User-Agent": "drosh-icon-fetch/1.0"}

# SVG attributes inherited down the element tree.
STYLE_ATTRS = (
    "fill",
    "fill-rule",
    "stroke",
    "stroke-width",
    "stroke-linecap",
    "stroke-linejoin",
)
DEFAULT_STYLE = {
    "fill": "black",
    "fill-rule": "nonzero",
    "stroke": "none",
    "stroke-width": "1",
    "stroke-linecap": "butt",
    "stroke-linejoin": "miter",
}


def read_manifest() -> list[tuple[str, str, str]]:
    """(Kotlin name, prefix, slug) in file order."""
    entries: list[tuple[str, str, str]] = []
    for raw in MANIFEST.read_text(encoding="utf-8").splitlines():
        line = raw.split("#", 1)[0].strip()
        if not line:
            continue
        name, _, spec = line.partition("=")
        prefix, _, slug = spec.strip().partition(":")
        name = name.strip()
        if not name or not prefix or not slug:
            raise SystemExit(f"manifest: bad line {raw!r}")
        entries.append((name, prefix, slug))
    return entries


def fetch(entries: list[tuple[str, str, str]]) -> dict[str, dict]:
    """Fetch every icon body, batched per Iconify prefix."""
    by_prefix: dict[str, list[str]] = {}
    for _, prefix, slug in entries:
        by_prefix.setdefault(prefix, []).append(slug)

    icons: dict[str, dict] = {}
    for prefix, slugs in by_prefix.items():
        for start in range(0, len(slugs), 40):
            chunk = slugs[start : start + 40]
            url = API.format(prefix=prefix) + "?icons=" + ",".join(chunk)
            request = urllib.request.Request(url, headers=HEADERS)
            with urllib.request.urlopen(request, timeout=30) as response:
                payload = json.load(response)
            missing = payload.get("not_found") or []
            if missing:
                raise SystemExit(f"{prefix}: not found: {', '.join(missing)}")
            for slug in chunk:
                icon = payload["icons"][slug]
                if icon.get("width", 16) != 16 or icon.get("height", 16) != 16:
                    raise SystemExit(f"{prefix}:{slug}: not a 16x16 icon")
                icons[f"{prefix}:{slug}"] = icon
    return icons


def fmt(value: float) -> str:
    """Compact number formatting for path data."""
    text = f"{value:.4f}".rstrip("0").rstrip(".")
    return "0" if text in ("", "-0") else text


def circle_path(cx: float, cy: float, rx: float, ry: float | None = None) -> str:
    ry = rx if ry is None else ry
    return (
        f"M{fmt(cx - rx)} {fmt(cy)}"
        f"a{fmt(rx)} {fmt(ry)} 0 1 0 {fmt(2 * rx)} 0"
        f"a{fmt(rx)} {fmt(ry)} 0 1 0 {fmt(-2 * rx)} 0Z"
    )


def rect_path(x: float, y: float, w: float, h: float, rx: float) -> str:
    if rx <= 0:
        return (
            f"M{fmt(x)} {fmt(y)}h{fmt(w)}v{fmt(h)}h{fmt(-w)}Z"
        )
    rx = min(rx, w / 2, h / 2)
    return (
        f"M{fmt(x + rx)} {fmt(y)}"
        f"h{fmt(w - 2 * rx)}a{fmt(rx)} {fmt(rx)} 0 0 1 {fmt(rx)} {fmt(rx)}"
        f"v{fmt(h - 2 * rx)}a{fmt(rx)} {fmt(rx)} 0 0 1 {fmt(-rx)} {fmt(rx)}"
        f"h{fmt(-(w - 2 * rx))}a{fmt(rx)} {fmt(rx)} 0 0 1 {fmt(-rx)} {fmt(-rx)}"
        f"v{fmt(-(h - 2 * rx))}a{fmt(rx)} {fmt(rx)} 0 0 1 {fmt(rx)} {fmt(-rx)}Z"
    )


def local(tag: str) -> str:
    return tag.rsplit("}", 1)[-1]


def shape_to_path(element: ElementTree.Element) -> str | None:
    tag = local(element.tag)
    attr = element.attrib
    if tag == "path":
        return attr.get("d")
    if tag == "circle":
        return circle_path(
            float(attr["cx"]), float(attr["cy"]), float(attr["r"])
        )
    if tag == "ellipse":
        return circle_path(
            float(attr["cx"]),
            float(attr["cy"]),
            float(attr["rx"]),
            float(attr["ry"]),
        )
    if tag == "line":
        return (
            f"M{fmt(float(attr['x1']))} {fmt(float(attr['y1']))}"
            f"L{fmt(float(attr['x2']))} {fmt(float(attr['y2']))}"
        )
    if tag in ("polyline", "polygon"):
        numbers = [float(n) for n in re.findall(r"-?\d*\.?\d+", attr["points"])]
        points = list(zip(numbers[0::2], numbers[1::2]))
        data = "M" + "L".join(f"{fmt(x)} {fmt(y)}" for x, y in points)
        return data + ("Z" if tag == "polygon" else "")
    if tag == "rect":
        width, height = float(attr["width"]), float(attr["height"])
        rx = float(attr.get("rx", attr.get("ry", "0")))
        return rect_path(
            float(attr["x"]), float(attr["y"]), width, height, rx
        )
    return None


def parse_body(body: str) -> list[tuple[str, dict[str, str]]]:
    """Return (path data, style) pairs from an Iconify SVG body."""
    root = ElementTree.fromstring(f'<svg xmlns="http://www.w3.org/2000/svg">{body}</svg>')
    result: list[tuple[str, dict[str, str]]] = []

    def walk(element: ElementTree.Element, inherited: dict[str, str]) -> None:
        style = dict(inherited)
        for key in STYLE_ATTRS:
            if key in element.attrib:
                style[key] = element.attrib[key]
        if "transform" in element.attrib:
            raise SystemExit(
                "icon has an SVG transform; extend the converter first: "
                + element.attrib["transform"]
            )
        if local(element.tag) != "g":
            data = shape_to_path(element)
            if data:
                result.append((data, style))
        for child in element:
            walk(child, style)

    walk(root, DEFAULT_STYLE)
    return result


def kt_cap(cap: str) -> str:
    return {"round": "Round", "square": "Square"}.get(cap, "Butt")


def kt_join(join: str) -> str:
    return {
        "round": "Round",
        "bevel": "Bevel",
    }.get(join, "Miter")


def build_icon(entries, icons) -> str:
    lines: list[str] = []
    lines.append("package dev.drosh.designsystem.icons")
    lines.append("")
    lines.append("import androidx.compose.ui.graphics.Color")
    lines.append("import androidx.compose.ui.graphics.PathFillType")
    lines.append("import androidx.compose.ui.graphics.SolidColor")
    lines.append("import androidx.compose.ui.graphics.StrokeCap")
    lines.append("import androidx.compose.ui.graphics.StrokeJoin")
    lines.append("import androidx.compose.ui.graphics.vector.ImageVector")
    lines.append("import androidx.compose.ui.graphics.vector.PathData")
    lines.append("import androidx.compose.ui.graphics.vector.addPathNodes")
    lines.append("import androidx.compose.ui.unit.dp")
    lines.append("")
    lines.append("/**")
    lines.append(" * Drosh's UI icon set, generated by tools/icons/fetch_ui_icons.py")
    lines.append(" * from tools/icons/ui_icons.txt.")
    lines.append(" *")
    lines.append(" * Gravity UI Icons (MIT) supply every glyph on a 16x16 grid. Icons are")
    lines.append(" * fill-based and tinted by Icon().")
    lines.append(" * Do not edit this file by hand: change the manifest and regenerate.")
    lines.append(" */")
    lines.append("object DroshIcons {")
    for name, prefix, slug in entries:
        lines.append(f"    val {name}: ImageVector get() = {field_of(prefix, slug)}")
    lines.append("")
    lines.append("    /** Text cursor (I-beam) on the same 24x24 grid. */")
    lines.append("    val Cursor: ImageVector get() = CursorVector")
    lines.append("}")
    lines.append("")

    emitted: set[str] = set()
    for name, prefix, slug in entries:
        field = field_of(prefix, slug)
        if field in emitted:
            continue
        emitted.add(field)
        icon = icons[f"{prefix}:{slug}"]
        paths = parse_body(icon["body"])
        lines.append(f"private val {field}: ImageVector by lazy(LazyThreadSafetyMode.NONE) {{")
        lines.append("    ImageVector.Builder(")
        lines.append(f'        name = "{prefix}-{slug}",')
        lines.append("        defaultWidth = 24.dp,")
        lines.append("        defaultHeight = 24.dp,")
        lines.append("        viewportWidth = 16f,")
        lines.append("        viewportHeight = 16f,")
        lines.append("    )")
        for data, style in paths:
            args: list[str] = []
            fill = style["fill"]
            stroke = style["stroke"]
            if style["fill-rule"] == "evenodd":
                args.append("pathFillType = PathFillType.EvenOdd,")
            args.append(
                'fill = null,'
                if fill == "none" or fill.startswith("url(")
                else "fill = SolidColor(Color.Black),"
            )
            if stroke == "none":
                args.append("stroke = null,")
            else:
                args.append("stroke = SolidColor(Color.Black),")
                args.append(f"strokeLineWidth = {float(style['stroke-width'])}f,")
                args.append(
                    f"strokeLineCap = StrokeCap.{kt_cap(style['stroke-linecap'])},",
                )
                args.append(
                    f"strokeLineJoin = StrokeJoin.{kt_join(style['stroke-linejoin'])},",
                )
            lines.append(f'        .addPath(addPathNodes("{escape(data)}"),')
            for arg in args:
                lines.append(f"            {arg}")
            lines.append("        )")
        lines.append("        .build()")
        lines.append("}")
        lines.append("")

    lines.append("/**")
    lines.append(" * A text cursor (I-beam) on the 24x24 grid: 12px bars top and bottom")
    lines.append(" * with a 3px stem. `Icon()` tints it like any other vector.")
    lines.append(" */")
    lines.append("private val CursorVector: ImageVector = ImageVector.Builder(")
    lines.append('    name = "DroshTextCursor",')
    lines.append("    defaultWidth = 24.dp,")
    lines.append("    defaultHeight = 24.dp,")
    lines.append("    viewportWidth = 24f,")
    lines.append("    viewportHeight = 24f,")
    lines.append(").addPath(")
    lines.append("    pathData = PathData {")
    lines.append("        moveTo(6f, 3f)")
    lines.append("        horizontalLineTo(18f)")
    lines.append("        verticalLineToRelative(2f)")
    lines.append("        horizontalLineTo(13.5f)")
    lines.append("        verticalLineTo(19f)")
    lines.append("        horizontalLineTo(18f)")
    lines.append("        verticalLineToRelative(2f)")
    lines.append("        horizontalLineTo(6f)")
    lines.append("        verticalLineTo(19f)")
    lines.append("        horizontalLineTo(10.5f)")
    lines.append("        verticalLineTo(5f)")
    lines.append("        horizontalLineTo(6f)")
    lines.append("        close()")
    lines.append("    },")
    lines.append("    fill = SolidColor(Color.Black),")
    lines.append(").build()")
    return "\n".join(lines) + "\n"


def pascal(slug: str) -> str:
    return "".join(part.capitalize() for part in re.split(r"[-_]", slug))


def field_of(prefix: str, slug: str) -> str:
    head = pascal(prefix)
    head = head[0].lower() + head[1:]
    return f"{head}{pascal(slug)}"


def escape(data: str) -> str:
    return data.replace("\\", "\\\\").replace('"', '\\"').replace("\n", " ")


def main() -> int:
    entries = read_manifest()
    icons = fetch(entries)
    OUTPUT.write_text(build_icon(entries, icons), encoding="utf-8")
    print(f"wrote {OUTPUT.relative_to(ROOT)} ({len(entries)} icons)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
