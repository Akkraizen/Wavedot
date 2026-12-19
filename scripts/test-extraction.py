import os
import shutil
import subprocess
import tempfile
from pathlib import Path

root = Path(__file__).resolve().parents[1]
env = dict(
    os.environ,
    CARGO_TARGET_DIR=os.environ.get("CARGO_TARGET_DIR", str(root / "target")),
    CARGO_BUILD_JOBS="2",
)


def run(directory, *args, **extra):
    result = subprocess.run(
        args,
        cwd=directory,
        env={**env, **extra},
        check=True,
        text=True,
        stdout=subprocess.PIPE,
    )
    return result.stdout.strip()


with tempfile.TemporaryDirectory() as temp:
    temp = Path(temp)
    app = temp / "app"
    app.mkdir()
    for name in ["Cargo.toml", "Cargo.lock"]:
        shutil.copy(root / name, app)
    for name in ["core", "client", "docs"]:
        shutil.copytree(root / name, app / name)
    bundle = app / "client/bundle/Cargo.toml"
    bare = "".join(
        line
        for line in bundle.read_text().splitlines(True)
        if not line.startswith("plugin-")
    )
    bundle.write_text(bare)
    run(
        app,
        "cargo",
        "test",
        "--offline",
        "-p",
        "wavedot-bundle",
        "-p",
        "wavedot-host",
        WAVEDOT_EXPECT_PLUGINS="",
    )
    run(app, "cargo", "build", "--offline", "-p", "wavedot", WAVEDOT_EXPECT_PLUGINS="")
    print("Local-only bundle passed", flush=True)

    packages = [root / "examples/hello"]
    packages.extend(
        sorted(path.parent for path in (root / "plugins").glob("*/Cargo.toml"))
    )
    for package in packages:
        name = package.name
        plugin = temp / name
        shutil.copytree(
            package,
            plugin,
            ignore=shutil.ignore_patterns("target", ".git", "*.local", ".env"),
        )
        run(plugin, "git", "init", "-q")
        run(plugin, "git", "add", "Cargo.toml", "src")
        if (plugin / "build.rs").exists():
            run(plugin, "git", "add", "build.rs")
        run(
            plugin,
            "git",
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "--no-gpg-sign",
            "-qm",
            "Example",
        )
        rev = run(plugin, "git", "rev-parse", "HEAD")
        dependency = f'plugin-{name} = {{ git = "{plugin.as_uri()}", rev = "{rev}" }}'
        bundle.write_text(
            bare.replace("[dependencies]", "[dependencies]\n" + dependency)
        )
        shutil.copy(root / "Cargo.lock", app)
        fetch = subprocess.run(
            ["cargo", "tree", "-p", "wavedot-bundle"],
            cwd=app,
            capture_output=True,
            env={**env, "CARGO_NET_OFFLINE": "false", "CARGO_NET_RETRY": "0"},
        )
        if fetch.returncode:
            print(
                "Retrying resolution with the cached registry and local Git checkout",
                flush=True,
            )
            run(app, "cargo", "tree", "--offline", "-p", "wavedot-bundle")
        run(
            app,
            "cargo",
            "test",
            "--offline",
            "-p",
            "wavedot-bundle",
            "-p",
            f"plugin-{name}",
            WAVEDOT_EXPECT_PLUGINS=name,
        )
        print(f"Git plugin {name} passed", flush=True)

run(root, "cargo", "build", "--locked", "--offline", "-p", "wavedot")
run(root, "cargo", "test", "--locked", "--offline", "-p", "wavedot-bundle")
print("Restored bundle passed", flush=True)
