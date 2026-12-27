#!/usr/bin/env python3
"""Writes native/libraries.json for About › Libraries: the direct dependencies of the shared
core and of each app (Rust crates from Cargo.lock, Android libraries from Gradle), with the
newest release on crates.io, Google Maven or Maven Central today.
Run before a release build. The apps never check online themselves."""
import datetime, json, pathlib, re, urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent / "native"
PURPOSE = {
    "rusqlite": "SQLite database with full-text search",
    "snow": "Noise protocol encryption",
    "iroh": "Sync over the internet (hole punching and relays)",
    "tokio": "Async runtime for the internet connection",
    "spake2": "Password-authenticated pairing (one-time codes)",
    "blake3": "Hashing and key derivation",
    "getrandom": "Secure random numbers",
    "image": "Image decoding and encoding",
    "rustls": "TLS for link previews and downloads",
    "webpki-roots": "Trusted TLS certificates",
    "scraper": "Reading link preview pages",
    "serde": "Data serialisation",
    "serde_json": "JSON",
    "socket2": "Network sockets",
    "if-addrs": "Network interface addresses",
    "tempfile": "Safe temporary files",
    "url": "URL parsing",
    "sha2": "SHA-2 checksums",
    "libc": "Operating system interface",
    "jni": "Bridge between the Rust core and Android",
    "qrcode": "QR codes for pairing",
    "androidx.compose:compose-bom-alpha": "Jetpack Compose (Material 3 interface)",
    "androidx.activity:activity-compose": "Activity integration for Compose",
    "androidx.core:core-ktx": "Android platform helpers",
    "androidx.lifecycle:lifecycle-runtime-compose": "Lifecycle-aware interface",
    "androidx.camera:camera-camera2": "Camera for scanning pairing QR codes",
    "androidx.camera:camera-lifecycle": "Camera lifecycle",
    "androidx.camera:camera-view": "Camera preview",
    "com.google.zxing:core": "QR code scanning",
    "cz.adaptech.tesseract4android:tesseract4android": "Text recognition (OCR) in images",
    "slint": "User interface toolkit",
    "slint-build": "User interface compiler",
    "arboard": "Clipboard access",
    "ashpd": "Desktop portals (file chooser, keyboard access)",
    "x11rb": "X11 windows, drag and drop",
    "zbus": "D-Bus",
    "qrcode": "QR codes for pairing",
    "futures-lite": "Async helpers",
    "tesseract": "Text recognition (OCR)",
    "windows": "Windows APIs (clipboard, keyboard, tray, OCR, file dialogs)",
    "windows-core": "Windows API support types",
    "windows-sys": "Windows APIs (local time)",
    "objc2": "Bridge to macOS frameworks",
    "objc2-app-kit": "macOS windows, menu bar and pasteboard",
    "objc2-vision": "Text recognition (Apple Vision)",
}

def direct(manifest):
    """Dependency names from [dependencies], [build-dependencies] and target sections."""
    names, section = set(), ""
    for line in manifest.read_text().splitlines():
        line = line.strip()
        if line.startswith("["):
            section = line.strip("[]")
            continue
        if section.endswith("dependencies") and "=" in line and not line.startswith("#"):
            names.add(line.split("=", 1)[0].strip())
    names.discard("featherclip-core")
    names.discard("featherclip-desktop")
    return sorted(names)

def locked():
    versions = {}
    text = (ROOT / "Cargo.lock").read_text()
    for name, version in re.findall(r'name = "([^"]+)"\nversion = "([^"]+)"', text):
        versions.setdefault(name, []).append(version)
    return versions

def newest(name):
    request = urllib.request.Request(
        f"https://crates.io/api/v1/crates/{name}",
        headers={"User-Agent": "featherclip-build (library version check)"},
    )
    try:
        with urllib.request.urlopen(request, timeout=20) as response:
            crate = json.load(response)["crate"]
        # Betas are acceptable for FeatherClip, so compare with the newest release.
        return crate.get("newest_version") or crate.get("max_version") or ""
    except Exception:
        return ""

def maven(coordinate):
    """Newest version (betas included) from Google Maven, else Maven Central."""
    group, artifact = coordinate.split(":")
    path = f"{group.replace('.', '/')}/{artifact}/maven-metadata.xml"
    for base in ("https://dl.google.com/android/maven2/", "https://repo1.maven.org/maven2/"):
        request = urllib.request.Request(base + path, headers={"User-Agent": "featherclip-build (library version check)"})
        try:
            with urllib.request.urlopen(request, timeout=20) as response:
                xml = response.read().decode()
        except Exception:
            continue
        versions = re.findall(r"<version>([^<]+)</version>", xml)
        if versions:
            return max(versions, key=version_key)
    return ""

def version_key(version):
    # 1.7.0 > 1.7.0-rc01 > 1.7.0-beta02 > 1.7.0-alpha03; dates (2026.11.01) sort as numbers.
    main, _, suffix = version.partition("-")
    numbers = [int(x) if x.isdigit() else 0 for x in main.split(".")]
    rank = {"": 4, "rc": 3, "beta": 2, "alpha": 1, "dev": 0}
    kind = re.match(r"[a-zA-Z]*", suffix).group(0).lower()
    tail = re.findall(r"\d+", suffix)
    return numbers, rank.get(kind, 0), [int(x) for x in tail]

def gradle():
    text = (ROOT.parent / "android/app/build.gradle.kts").read_text()
    return re.findall(r'(?:implementation|platform)\("([\w.-]+:[\w.-]+):([\w.-]+)"\)', text)

def main():
    versions = locked()
    groups = []
    # A desktop app lists its own crates plus those of the shared desktop crate.
    for title, manifests, platform in (
        ("Shared core", ["core/Cargo.toml"], ""),
        ("Linux app", ["desktop/Cargo.toml", "linux/Cargo.toml"], "linux"),
        ("macOS app", ["desktop/Cargo.toml", "macos/Cargo.toml"], "macos"),
        ("Windows app", ["desktop/Cargo.toml", "windows/Cargo.toml"], "windows"),
        ("Android app", ["android/Cargo.toml"], "android"),
    ):
        libraries = []
        for name in sorted({name for manifest in manifests for name in direct(ROOT / manifest)}):
            version = max(versions.get(name, ["?"]), key=lambda v: [int(x) if x.isdigit() else 0 for x in re.split(r"[.+-]", v)])
            libraries.append({
                "name": name,
                "version": version,
                "latest": newest(name),
                "purpose": PURPOSE.get(name, ""),
            })
        if platform == "android":
            for coordinate, version in gradle():
                libraries.append({
                    # "core" alone says nothing: com.google.zxing:core becomes zxing-core.
                    "name": coordinate.split(":")[1] if not coordinate.endswith(":core") else coordinate.split(":")[0].split(".")[-1] + "-core",
                    "coordinate": coordinate,
                    "version": version,
                    "latest": maven(coordinate),
                    "purpose": PURPOSE.get(coordinate, ""),
                })
        groups.append({"title": title, "platform": platform, "libraries": libraries})
    output = {"checked": datetime.date.today().isoformat(), "groups": groups}
    (ROOT / "libraries.json").write_text(json.dumps(output, indent=1) + "\n")
    stale = [l["name"] for g in groups for l in g["libraries"] if l["latest"] and l["latest"] != l["version"]]
    print(f"{sum(len(g['libraries']) for g in groups)} libraries, newer available: {', '.join(stale) or 'none'}")

main()
