#!/usr/bin/env python3
"""Build the Rust engine and embed it in the self-contained index.html."""

import base64
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent
MANIFEST = ROOT / "engine" / "Cargo.toml"
TARGET = "wasm32-unknown-unknown"
WASM = ROOT / "engine" / "target" / TARGET / "release" / "go9x9.wasm"
TEMPLATE = ROOT / "src" / "template.html"
PRACTICE_JS = ROOT / "src" / "practice.js"
SCENARIOS_JSON = ROOT / "src" / "scenarios.json"
OUTPUT = ROOT / "index.html"
TOKEN = "__WASM_BASE64__"
PRACTICE_TOKEN = "__PRACTICE_JS__"
SCENARIOS_TOKEN = "__SCENARIOS_JSON__"
TOKENS = (TOKEN, PRACTICE_TOKEN, SCENARIOS_TOKEN)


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
    for token in TOKENS:
        if template.count(token) != 1:
            raise RuntimeError(f"{TEMPLATE} must contain exactly one {token} token")

    practice_js = PRACTICE_JS.read_text(encoding="utf-8")
    scenarios = json.loads(SCENARIOS_JSON.read_text(encoding="utf-8"))
    if not isinstance(scenarios, list) or not scenarios:
        raise RuntimeError(f"{SCENARIOS_JSON} must contain a non-empty JSON array")
    scenarios_json = json.dumps(scenarios, ensure_ascii=False, separators=(",", ":"))
    scenarios_json = scenarios_json.replace("<", "\\u003c")
    wasm_size = WASM.stat().st_size
    payload = base64.b64encode(WASM.read_bytes()).decode("ascii")
    html = (template.replace(PRACTICE_TOKEN, practice_js)
            .replace(SCENARIOS_TOKEN, scenarios_json)
            .replace(TOKEN, payload))
    for token in TOKENS:
        if token in html:
            raise RuntimeError(f"The {token} placeholder was not fully replaced")

    temporary = OUTPUT.with_suffix(".html.tmp")
    temporary.write_text(html, encoding="utf-8")
    temporary.replace(OUTPUT)
    print(f"Built {OUTPUT.name}: {len(html.encode('utf-8')):,} bytes "
          f"(embedded Wasm: {wasm_size:,} bytes)")
    print("Open index.html in a browser; no server or network is required.")


if __name__ == "__main__":
    main()
