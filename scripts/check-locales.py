import json
import re
from pathlib import Path
from xml.etree import ElementTree

root = Path(__file__).resolve().parents[1]
ui = root / "client/ui"
resources = root / "client/android/res"


def read(path):
    def unique(pairs):
        strings = {}
        for key, value in pairs:
            if key in strings or not isinstance(value, str) or not value.strip():
                raise SystemExit(f"{path} contains a duplicate or empty string for {key}")
            strings[key] = value
        return strings

    if path.suffix == ".xml":
        return unique((node.attrib["name"], node.text) for node in ElementTree.parse(path).findall("string"))
    return json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique)


def compare(original, path):
    translated = read(path)
    different = original.keys() ^ translated.keys()
    if different:
        raise SystemExit(f"{path} has different keys {sorted(different)}")
    for key, text in original.items():
        if sorted(re.findall(r"\{\w+\}", text)) != sorted(re.findall(r"\{\w+\}", translated[key])):
            raise SystemExit(f"{path} has different placeholders for {key}")


def check_catalog(folder):
    english = read(folder / "en.json")
    compare(english, folder / "ru.json")
    for path in folder.glob("*.json"):
        if path.stem not in ("en", "ru"):
            compare(english, path)
    return english


catalog = check_catalog(ui / "locales")
plugins = list(root.glob("plugins/*/src/locales"))
for plugin in plugins:
    check_catalog(plugin)
android = read(resources / "values/strings.xml")
compare(android, resources / "values-ru/strings.xml")
for path in resources.glob("values-*/strings.xml"):
    if path.parent.name != "values-ru":
        compare(android, path)
required = set()
for file in ui.glob("*.js"):
    script = file.read_text(encoding="utf-8")
    required.update(re.findall(r"\btr\('([^']+)'\s*[,)]", script))
    for key in re.findall(r"\bplural\('([^']+)'", script):
        required.update(f"{key}.{form}" for form in ("one", "few", "many", "other"))
required.update("theme." + mode for mode in ("light", "dark", "system"))
required.update("player.repeat" + mode for mode in ("One", "All", "Off"))
host_labels = {text for key, text in catalog.items() if key.startswith(("error.", "status.")) or key == "login.expired"}
for folder in ("client/host/src", "core/model/src"):
    for file in (root / folder).rglob("*.rs"):
        errors = set(re.findall(r'(?:bad|Err)\(\s*"([^"]+)"', file.read_text(encoding="utf-8")))
        if errors - host_labels:
            raise SystemExit(f"Unmapped messages in {file} {sorted(errors - host_labels)}")
if required - catalog.keys():
    raise SystemExit(f"Missing UI strings {sorted(required - catalog.keys())}")
print(f"Verified {len(catalog)} UI strings, {len(plugins)} plugin catalogs and {len(android)} Android strings")
