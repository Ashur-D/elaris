#!/usr/bin/env python3
"""Link the real optimized SwiftUI bridge without building all of Elaris."""
import json
import os
from pathlib import Path
import platform
import subprocess
import tempfile
import tomllib


ROOT = Path(__file__).resolve().parents[1]
UI = ROOT / "crates/elaris-ui"


def main():
    if platform.system() != "Darwin":
        raise SystemExit("This check requires the macOS Xcode toolchain.")

    config = tomllib.loads((ROOT / ".cargo/config.toml").read_text())["env"]
    env = os.environ.copy()
    for name in ("MACOSX_DEPLOYMENT_TARGET", "ELARIS_SWIFTUI_SOURCES"):
        value = config[name]
        path = value["value"]
        if value.get("relative"):
            path = str(ROOT / path)
        env.setdefault(name, path)
    env.update(
        CARGO_CFG_TARGET_OS="macos",
        CARGO_CFG_TARGET_ARCH={"arm64": "aarch64", "x86_64": "x86_64"}[platform.machine()],
        CARGO_FEATURE_NATIVE_SWIFTUI="1",
        OPT_LEVEL="3",
    )

    with tempfile.TemporaryDirectory(prefix="elaris-swiftui-link-") as directory:
        work = Path(directory)
        env["OUT_DIR"] = directory
        harness = work / "harness.rs"
        harness.write_text(
            f'#[path = {json.dumps(str(UI / "build/swiftui.rs"))}]\n'
            'mod swiftui;\nfn main() { swiftui::compile().unwrap(); }\n'
        )
        subprocess.run(
            ["rustc", "--edition=2024", str(harness), "-o", str(work / "harness")],
            cwd=UI, env=env, check=True,
        )
        result = subprocess.check_output(
            [str(work / "harness")], cwd=UI, env=env, text=True
        )
        search = []
        libraries = []
        for line in result.splitlines():
            if line.startswith("cargo::rustc-link-search="):
                search.extend(["-L", line.split("=", 1)[1]])
            elif line.startswith("cargo::rustc-link-lib="):
                libraries.extend(["-l", line.split("=", 1)[1]])

        # Model Cargo's actual two-stage link: a Rust rlib containing the Swift
        # archive, then an executable referring to its exported symbol.
        wrapper = work / "wrapper.rs"
        wrapper.write_text(
            'use std::ffi::c_void;\n'
            'unsafe extern "C" { '
            'fn elaris_swiftui_create(name: *const c_void, custom: bool) -> *mut c_void; }\n'
            'pub fn retain_symbol() { std::hint::black_box(elaris_swiftui_create '
            'as unsafe extern "C" fn(*const c_void, bool) -> *mut c_void); }\n'
        )
        rlib = work / "libswiftui_link.rlib"
        subprocess.run(
            ["rustc", "--edition=2024", "--crate-type=rlib", "--crate-name", "swiftui_link",
             "-C", "opt-level=3", str(wrapper), *search, *libraries, "-o", str(rlib)],
            cwd=UI, env=env, check=True,
        )
        entry = work / "main.rs"
        entry.write_text("fn main() { swiftui_link::retain_symbol(); }\n")
        executable = work / "swiftui_link"
        subprocess.run(
            ["rustc", "--edition=2024", "-C", "opt-level=3", str(entry),
             "--extern", f"swiftui_link={rlib}", *search, "-o", str(executable)],
            cwd=UI, env=env, check=True,
        )
        subprocess.run([str(executable)], env=env, check=True)
        print("Optimized SwiftUI bridge linked and loaded successfully.")


if __name__ == "__main__":
    main()
