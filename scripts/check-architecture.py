import tomllib
from pathlib import Path

root = Path(__file__).resolve().parents[1]
boundaries = {
    "core/model": set(),
    "core/plugin-api": {"wavedot-model"},
    "client/host": {"wavedot-model", "wavedot-plugin-api"},
    "client/bundle": {"wavedot-plugin-api"},
    "client/desktop": {"wavedot-bundle", "wavedot-host"},
    "client/android": {"wavedot-bundle", "wavedot-host"},
    "client/native": {"wavedot-bundle", "wavedot-host", "wavedot-model"},
}


def check(condition, message):
    if not condition:
        raise SystemExit(message)


def dependencies(path):
    manifest = tomllib.loads(path.read_text())
    for section in ("dependencies", "dev-dependencies", "build-dependencies"):
        for key, spec in manifest.get(section, {}).items():
            yield key, spec.get("package", key) if isinstance(spec, dict) else key


for directory, allowed in boundaries.items():
    for key, name in dependencies(root / directory / "Cargo.toml"):
        if directory == "core/model":
            check(name == "serde", f"Unexpected model dependency {name}")
        if name.startswith("wavedot"):
            check(name in allowed, f"{directory} cannot use {name}")
        if key.startswith("plugin-") or name.startswith("plugin-"):
            check(directory == "client/bundle", f"Only the bundle can import {name}")

for folder in ("plugins", "examples"):
    for path in (root / folder).glob("*/Cargo.toml"):
        check(
            set(dependencies(path)) == {("wavedot-plugin-api", "wavedot-plugin-api")},
            f"{path} must depend only on the SDK",
        )

print("Architecture checks passed")
