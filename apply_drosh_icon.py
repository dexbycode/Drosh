#!/usr/bin/env python3
"""
Drosh icon installer (blue layered ">>" icon, gradient adaptive icon).

Replaces the Android launcher icon with the new Drosh icon:
  - adaptive icon (gradient foreground / background / monochrome vector XML)
  - legacy PNG mipmaps (only when minSdk < 26)
  - fastlane store icon (if fastlane/metadata/android exists)

Usage:
  python3 apply_drosh_icon.py [PROJECT_ROOT] [--dry-run] [--no-legacy] [--extras]
"""
import argparse, glob, os, re, shutil, struct, subprocess, sys, tempfile

NS = 'xmlns:android="http://schemas.android.com/apk/res/android"'
FOREGROUND_XML = '<?xml version="1.0" encoding="utf-8"?>\n<vector xmlns:android="http://schemas.android.com/apk/res/android"\n    xmlns:aapt="http://schemas.android.com/aapt"\n    android:width="108dp"\n    android:height="108dp"\n    android:viewportWidth="108"\n    android:viewportHeight="108">\n    <group\n        android:pivotX="256"\n        android:pivotY="256"\n        android:scaleX="0.1654"\n        android:scaleY="0.1654"\n        android:translateX="-202"\n        android:translateY="-202">\n        <path\n            android:strokeColor="#B9C8FF"\n            android:strokeWidth="14"\n            android:strokeLineCap="round"\n            android:pathData="M182.59 148.85L168.49 115.69" />\n        <path\n            android:strokeColor="#B9C8FF"\n            android:strokeWidth="14"\n            android:strokeLineCap="round"\n            android:pathData="M323.5 148.85L354.14 115.69" />\n        <path android:pathData="M115 253.31C130.42 191.45 193.07 141.31 254.92 141.31C316.78 141.31 354.42 191.45 339 253.31Z">\n            <aapt:attr name="android:fillColor">\n                <gradient\n                    android:type="linear"\n                    android:startX="115" android:startY="141.31"\n                    android:endX="342.42" android:endY="253.31">\n                    <item android:offset="0" android:color="#DCE5FF" />\n                    <item android:offset="1" android:color="#B9C8FF" />\n                </gradient>\n            </aapt:attr>\n        </path>\n        <path android:pathData="M153.69 191.31L361.69 191.31C378.26 191.31 388.35 204.74 384.21 221.31L357.79 327.31C353.65 343.88 336.87 357.31 320.31 357.31L112.31 357.31C95.74 357.31 85.65 343.88 89.79 327.31L116.21 221.31C120.35 204.74 137.13 191.31 153.69 191.31Z">\n            <aapt:attr name="android:fillColor">\n                <gradient\n                    android:type="linear"\n                    android:startX="88.87" android:startY="191.31"\n                    android:endX="385.13" android:endY="357.31">\n                    <item android:offset="0" android:color="#4F8DFF" />\n                    <item android:offset="1" android:color="#4A5BFF" />\n                </gradient>\n            </aapt:attr>\n        </path>\n        <path android:pathData="M191.69 237.31L399.69 237.31C416.26 237.31 426.35 250.74 422.21 267.31L395.79 373.31C391.65 389.88 374.87 403.31 358.31 403.31L150.31 403.31C133.74 403.31 123.65 389.88 127.79 373.31L154.21 267.31C158.35 250.74 175.13 237.31 191.69 237.31Z">\n            <aapt:attr name="android:fillColor">\n                <gradient\n                    android:type="linear"\n                    android:startX="126.87" android:startY="237.31"\n                    android:endX="423.13" android:endY="403.31">\n                    <item android:offset="0" android:color="#F3F6FF" />\n                    <item android:offset="1" android:color="#D3DBFF" />\n                </gradient>\n            </aapt:attr>\n        </path>\n        <path\n            android:strokeColor="#3552E8"\n            android:strokeAlpha=".38"\n            android:strokeWidth="20"\n            android:strokeLineJoin="miter"\n            android:strokeMiterLimit="10"\n            android:pathData="M231.48 286.31L257 320.31L214.52 354.31" />\n        <path\n            android:strokeColor="#3552E8"\n            android:strokeAlpha="1"\n            android:strokeWidth="20"\n            android:strokeLineJoin="miter"\n            android:strokeMiterLimit="10"\n            android:pathData="M275.48 286.31L301 320.31L258.52 354.31" />\n    </group>\n</vector>\n'
MONOCHROME_XML = '<?xml version="1.0" encoding="utf-8"?>\n<vector xmlns:android="http://schemas.android.com/apk/res/android"\n    android:width="108dp"\n    android:height="108dp"\n    android:viewportWidth="108"\n    android:viewportHeight="108">\n    <group\n        android:pivotX="256"\n        android:pivotY="256"\n        android:scaleX="0.1654"\n        android:scaleY="0.1654"\n        android:translateX="-202"\n        android:translateY="-202">\n        <path\n            android:strokeColor="#FFFFFF"\n            android:strokeAlpha="0.45"\n            android:strokeWidth="14"\n            android:strokeLineCap="round"\n            android:pathData="M182.59 148.85L168.49 115.69" />\n        <path\n            android:strokeColor="#FFFFFF"\n            android:strokeAlpha="0.45"\n            android:strokeWidth="14"\n            android:strokeLineCap="round"\n            android:pathData="M323.5 148.85L354.14 115.69" />\n        <path\n            android:fillColor="#FFFFFF"\n            android:fillAlpha="0.45"\n            android:pathData="M115 253.31C130.42 191.45 193.07 141.31 254.92 141.31C316.78 141.31 354.42 191.45 339 253.31Z" />\n        <path\n            android:fillColor="#FFFFFF"\n            android:fillAlpha="0.7"\n            android:pathData="M153.69 191.31L361.69 191.31C378.26 191.31 388.35 204.74 384.21 221.31L357.79 327.31C353.65 343.88 336.87 357.31 320.31 357.31L112.31 357.31C95.74 357.31 85.65 343.88 89.79 327.31L116.21 221.31C120.35 204.74 137.13 191.31 153.69 191.31Z" />\n        <path\n            android:fillColor="#FFFFFF"\n            android:fillType="evenOdd"\n            android:pathData="M191.69 237.31L399.69 237.31C416.26 237.31 426.35 250.74 422.21 267.31L395.79 373.31C391.65 389.88 374.87 403.31 358.31 403.31L150.31 403.31C133.74 403.31 123.65 389.88 127.79 373.31L154.21 267.31C158.35 250.74 175.13 237.31 191.69 237.31ZM243.18 318.56L208.27 346.5L220.77 362.12L270.82 322.06L239.47 280.31L223.48 292.31ZM287.18 318.56L252.27 346.5L264.77 362.12L314.82 322.06L283.47 280.31L267.48 292.31Z" />\n    </group>\n</vector>\n'
BACKGROUND_XML = '<?xml version="1.0" encoding="utf-8"?>\n<vector xmlns:android="http://schemas.android.com/apk/res/android"\n    android:width="108dp"\n    android:height="108dp"\n    android:viewportWidth="108"\n    android:viewportHeight="108">\n    <path\n        android:fillColor="#0A0B10"\n        android:pathData="M0,0h108v108h-108z" />\n</vector>\n'
LEGACY_SVG = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512" role="img" aria-labelledby="t">\n<title id="t">Drosh</title><defs><linearGradient id="gb" gradientUnits="userSpaceOnUse" x1="115" y1="141.31" x2="342.42" y2="253.31"><stop offset="0" stop-color="#DCE5FF"/><stop offset="1" stop-color="#B9C8FF"/></linearGradient><linearGradient id="gm" gradientUnits="userSpaceOnUse" x1="88.87" y1="191.31" x2="385.13" y2="357.31"><stop offset="0" stop-color="#4F8DFF"/><stop offset="1" stop-color="#4A5BFF"/></linearGradient><linearGradient id="gf" gradientUnits="userSpaceOnUse" x1="126.87" y1="237.31" x2="423.13" y2="403.31"><stop offset="0" stop-color="#F3F6FF"/><stop offset="1" stop-color="#D3DBFF"/></linearGradient></defs><rect width="512" height="512" rx="112" fill="#0A0B10"/>\n<g stroke="#B9C8FF" stroke-width="14" stroke-linecap="round" fill="none"><line x1="182.59" y1="148.85" x2="168.49" y2="115.69"/><line x1="323.5" y1="148.85" x2="354.14" y2="115.69"/></g>\n<path d="M115 253.31C130.42 191.45 193.07 141.31 254.92 141.31C316.78 141.31 354.42 191.45 339 253.31Z" fill="url(#gb)"/>\n<path d="M153.69 191.31L361.69 191.31C378.26 191.31 388.35 204.74 384.21 221.31L357.79 327.31C353.65 343.88 336.87 357.31 320.31 357.31L112.31 357.31C95.74 357.31 85.65 343.88 89.79 327.31L116.21 221.31C120.35 204.74 137.13 191.31 153.69 191.31Z" fill="url(#gm)"/>\n<path d="M191.69 237.31L399.69 237.31C416.26 237.31 426.35 250.74 422.21 267.31L395.79 373.31C391.65 389.88 374.87 403.31 358.31 403.31L150.31 403.31C133.74 403.31 123.65 389.88 127.79 373.31L154.21 267.31C158.35 250.74 175.13 237.31 191.69 237.31Z" fill="url(#gf)"/>\n<g fill="none" stroke="#3552E8" stroke-width="20" stroke-linejoin="miter" stroke-miterlimit="10"><path d="M231.48 286.31L257 320.31L214.52 354.31" stroke-opacity=".38"/><path d="M275.48 286.31L301 320.31L258.52 354.31"/></g>\n</svg>\n'
LEGACY_ROUND_SVG = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512" role="img" aria-labelledby="t">\n<title id="t">Drosh</title><defs><linearGradient id="gb" gradientUnits="userSpaceOnUse" x1="115" y1="141.31" x2="342.42" y2="253.31"><stop offset="0" stop-color="#DCE5FF"/><stop offset="1" stop-color="#B9C8FF"/></linearGradient><linearGradient id="gm" gradientUnits="userSpaceOnUse" x1="88.87" y1="191.31" x2="385.13" y2="357.31"><stop offset="0" stop-color="#4F8DFF"/><stop offset="1" stop-color="#4A5BFF"/></linearGradient><linearGradient id="gf" gradientUnits="userSpaceOnUse" x1="126.87" y1="237.31" x2="423.13" y2="403.31"><stop offset="0" stop-color="#F3F6FF"/><stop offset="1" stop-color="#D3DBFF"/></linearGradient></defs><rect width="512" height="512" rx="256" fill="#0A0B10"/>\n<g stroke="#B9C8FF" stroke-width="14" stroke-linecap="round" fill="none"><line x1="182.59" y1="148.85" x2="168.49" y2="115.69"/><line x1="323.5" y1="148.85" x2="354.14" y2="115.69"/></g>\n<path d="M115 253.31C130.42 191.45 193.07 141.31 254.92 141.31C316.78 141.31 354.42 191.45 339 253.31Z" fill="url(#gb)"/>\n<path d="M153.69 191.31L361.69 191.31C378.26 191.31 388.35 204.74 384.21 221.31L357.79 327.31C353.65 343.88 336.87 357.31 320.31 357.31L112.31 357.31C95.74 357.31 85.65 343.88 89.79 327.31L116.21 221.31C120.35 204.74 137.13 191.31 153.69 191.31Z" fill="url(#gm)"/>\n<path d="M191.69 237.31L399.69 237.31C416.26 237.31 426.35 250.74 422.21 267.31L395.79 373.31C391.65 389.88 374.87 403.31 358.31 403.31L150.31 403.31C133.74 403.31 123.65 389.88 127.79 373.31L154.21 267.31C158.35 250.74 175.13 237.31 191.69 237.31Z" fill="url(#gf)"/>\n<g fill="none" stroke="#3552E8" stroke-width="20" stroke-linejoin="miter" stroke-miterlimit="10"><path d="M231.48 286.31L257 320.31L214.52 354.31" stroke-opacity=".38"/><path d="M275.48 286.31L301 320.31L258.52 354.31"/></g>\n</svg>\n'

def adaptive_xml(name):
    return f"""<?xml version="1.0" encoding="utf-8"?>
<adaptive-icon {NS}>
    <background android:drawable="@drawable/{name}_background" />
    <foreground android:drawable="@drawable/{name}_foreground" />
    <monochrome android:drawable="@drawable/{name}_monochrome" />
</adaptive-icon>
"""

def legacy_svg(round_=False):
    return LEGACY_ROUND_SVG if round_ else LEGACY_SVG

def full_svg():
    return LEGACY_SVG

# ---------- rendering (resvg-py -> rsvg-convert -> inkscape -> magick) ----------
def render_png(svg, size, out):
    try:
        import resvg_py
    except ImportError:
        subprocess.run([sys.executable, "-m", "pip", "install", "--quiet", "resvg-py"],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            import resvg_py
        except ImportError:
            resvg_py = None
    if resvg_py:
        data = bytes(resvg_py.svg_to_bytes(svg_string=svg, width=size))
        with open(out, "wb") as f:
            f.write(data)
        return True
    with tempfile.NamedTemporaryFile("w", suffix=".svg", delete=False) as t:
        t.write(svg)
        tmp = t.name
    try:
        for cmd in (["rsvg-convert", "-w", str(size), "-h", str(size), tmp, "-o", out],
                    ["inkscape", tmp, "-w", str(size), "-h", str(size), "-o", out],
                    ["magick", "-background", "none", tmp, "-resize", f"{size}x{size}", out],
                    ["convert", "-background", "none", tmp, "-resize", f"{size}x{size}", out]):
            if shutil.which(cmd[0]):
                if subprocess.run(cmd, capture_output=True).returncode == 0:
                    return True
    finally:
        os.unlink(tmp)
    return False

# ---------- project discovery ----------
SKIP = {".git", "build", ".gradle", "node_modules", ".idea"}

def walk(root):
    for d, dirs, files in os.walk(root):
        dirs[:] = [x for x in dirs if x not in SKIP]
        yield d, files

def find_manifest(root):
    best = None
    for d, files in walk(root):
        if "AndroidManifest.xml" in files:
            p = os.path.join(d, "AndroidManifest.xml")
            txt = open(p, encoding="utf-8", errors="ignore").read()
            if "android.intent.category.LAUNCHER" in txt:
                return p, txt
            best = best or (p, txt)
    return best or (None, None)

def read_min_sdk(module_dir):
    for g in ("build.gradle.kts", "build.gradle"):
        p = os.path.join(module_dir, g)
        if os.path.isfile(p):
            m = re.search(r"minSdk(?:Version)?\s*[= ]\s*(\d+)", open(p, encoding="utf-8", errors="ignore").read())
            if m:
                return int(m.group(1))
    return None

def png_size(path):
    with open(path, "rb") as f:
        h = f.read(24)
    if h[:8] == b"\x89PNG\r\n\x1a\n":
        return struct.unpack(">II", h[16:24])
    return None

# ---------- main ----------
def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("root", nargs="?", default=".")
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--no-legacy", action="store_true")
    ap.add_argument("--extras", action="store_true",
                    help="also overwrite existing icon.svg/logo.svg/drosh-icon.* files in the repo")
    a = ap.parse_args()
    root = os.path.abspath(a.root)

    manifest, txt = find_manifest(root)
    if not manifest:
        sys.exit("AndroidManifest.xml bulunamadi. PROJECT_ROOT dogru mu?")
    src_main = os.path.dirname(manifest)
    res = os.path.join(src_main, "res")
    module = os.path.dirname(os.path.dirname(src_main))
    m = re.search(r'android:icon="@mipmap/([\w]+)"', txt)
    name = m.group(1) if m else "ic_launcher"
    m2 = re.search(r'android:roundIcon="@mipmap/([\w]+)"', txt)
    round_name = m2.group(1) if m2 else name + "_round"
    min_sdk = read_min_sdk(module)
    legacy = (not a.no_legacy) and (min_sdk is None or min_sdk < 26)

    plan, remove = [], []
    stems = {name, round_name, f"{name}_foreground", f"{name}_background", f"{name}_monochrome"}
    for d in glob.glob(os.path.join(res, "mipmap-*")) + glob.glob(os.path.join(res, "drawable*")):
        for f in os.listdir(d):
            if os.path.splitext(f)[0] in stems and os.path.splitext(f)[1] in (".png", ".webp", ".jpg", ".xml"):
                remove.append(os.path.join(d, f))

    def w(path, content):
        plan.append((path, content))

    w(os.path.join(res, "drawable", f"{name}_foreground.xml"), FOREGROUND_XML)
    w(os.path.join(res, "drawable", f"{name}_monochrome.xml"), MONOCHROME_XML)
    w(os.path.join(res, "drawable", f"{name}_background.xml"), BACKGROUND_XML)
    w(os.path.join(res, "mipmap-anydpi-v26", f"{name}.xml"), adaptive_xml(name))
    if round_name != name:
        w(os.path.join(res, "mipmap-anydpi-v26", f"{round_name}.xml"), adaptive_xml(name))

    pngs = []
    if legacy:
        for dens, px in (("mdpi", 48), ("hdpi", 72), ("xhdpi", 96), ("xxhdpi", 144), ("xxxhdpi", 192)):
            pngs.append((os.path.join(res, f"mipmap-{dens}", f"{name}.png"), px, False))
            pngs.append((os.path.join(res, f"mipmap-{dens}", f"{round_name}.png"), px, True))
    for fl in glob.glob(os.path.join(root, "fastlane", "metadata", "android", "*", "images", "icon.png")):
        pngs.append((fl, 512, False))
    extras = []
    if a.extras:
        wanted = {"icon", "logo", "drosh-icon", "drosh_icon", "drosh-logo", "drosh_logo"}
        for d, files in walk(root):
            if os.sep + "res" + os.sep in d + os.sep or "fastlane" in d:
                continue
            for f in files:
                stem, ext = os.path.splitext(f)
                if stem.lower() in wanted and ext.lower() in (".svg", ".png"):
                    extras.append(os.path.join(d, f))

    print(f"Manifest : {os.path.relpath(manifest, root)}")
    print(f"Ikon adi : {name} / {round_name}   minSdk: {min_sdk or '?'}   legacy PNG: {'evet' if legacy else 'hayir'}")
    print(f"Silinecek: {len(remove)} eski dosya")
    for p in remove: print("  - " + os.path.relpath(p, root))
    print("Yazilacak:")
    for p, _ in plan: print("  + " + os.path.relpath(p, root))
    for p, px, _ in pngs: print(f"  + {os.path.relpath(p, root)} ({px}px)")
    for p in extras: print("  ~ " + os.path.relpath(p, root))
    if a.dry_run:
        print("\n--dry-run: hicbir sey degistirilmedi.")
        return

    for p in remove: os.remove(p)
    for p, content in plan:
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w", encoding="utf-8") as f: f.write(content)
    failed = 0
    for p, px, rnd in pngs:
        os.makedirs(os.path.dirname(p), exist_ok=True)
        if not render_png(legacy_svg(rnd), px, p): failed += 1
    for p in extras:
        if p.lower().endswith(".svg"):
            with open(p, "w", encoding="utf-8") as f: f.write(full_svg())
        else:
            sz = png_size(p)
            if sz and not render_png(full_svg(), sz[0], p): failed += 1
    if failed:
        print(f"\nUYARI: {failed} PNG uretilemedi. 'pip install resvg-py' ya da rsvg-convert/inkscape kur, tekrar calistir.")
    print("\nTamam. Kontrol: git status && ./gradlew assembleDebug")

if __name__ == "__main__":
    main()
