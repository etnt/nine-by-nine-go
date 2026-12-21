#!/usr/bin/env python3
"""Build the Rust engine and embed it in the self-contained index.html."""

import base64
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent
MANIFEST = ROOT / "engine" / "Cargo.toml"
TARGET = "wasm32-unknown-unknown"
WASM = ROOT / "engine" / "target" / TARGET / "release" / "go9x9.wasm"
TEMPLATE = ROOT / "src" / "template.html"
OUTPUT = ROOT / "index.html"
TOKEN = "__WASM_BASE64__"


def main() -> None:
    subprocess.run(
        [
            "cargo",
            "build",
            "--manifest-path",
            str(MANIFEST),
            "--target",
            TARGET,
            "--release",
        ],
        cwd=ROOT,
        check=True,
    )

    template = TEMPLATE.read_text(encoding="utf-8")
    if template.count(TOKEN) != 1:
        raise RuntimeError(f"{TEMPLATE} must contain exactly one {TOKEN} token")

    wasm_size = WASM.stat().st_size
    payload = base64.b64encode(WASM.read_bytes()).decode("ascii")
    html = template.replace(TOKEN, payload)
    if TOKEN in html:
        raise RuntimeError("The Wasm placeholder was not fully replaced")

    temporary = OUTPUT.with_suffix(".html.tmp")
    temporary.write_text(html, encoding="utf-8")
    temporary.replace(OUTPUT)
    print(f"Built {OUTPUT.name}: {len(html.encode('utf-8')):,} bytes "
          f"(embedded Wasm: {wasm_size:,} bytes)")
    print("Open index.html in a browser; no server or network is required.")


if __name__ == "__main__":
    main()
