"""S10-05's package check: LazyOS's `tools/lazyvm/package.py` finds the grants of a real Java
jar and a real Siesta jar (docs/os.md, "Packaging").

    python tools/package_test.py --lazyos <LazyOS checkout>

Each app in `tests/package/` is compiled against `lazy-api.jar` (built here from the
checkout's idl/), and its `--grants` output is compared with its hand-written `.grants` file:
`Watch.java` reaches notifications through `lazy.os` and subscribes to a health topic;
`serve.sie` serves its own interface (`store.midl`), publishes its topics, and calls the
clipboard and `healthd`. Packaged under another app id, `serve.jar` must be refused: an app
may serve only interfaces of its own domain.
"""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import javac  # noqa: E402
import lazy_api  # noqa: E402
import lazyrt  # noqa: E402
from common import BUILD, DIST, EXE, ROOT, die, java_sources  # noqa: E402

CASES = ROOT / "tests" / "package"
OUT = BUILD / "package-test"
STORE_IDL = CASES / "store.midl"
APP_ID = "os.lazy.packagetest"


def java_jar(api: Path) -> Path:
    classes = OUT / "watch-classes"
    javac.compile([CASES / "Watch.java"], classes, bootclasspath=DIST / "lazyrt.jar",
                  classpath=[api])
    return lazyrt.write_jar(classes, OUT / "Watch.jar")


def store_classes(lazyos: Path, api: Path) -> Path:
    """`store.midl`'s generated classes, which a real app would carry in its own jar."""
    gen, classes = OUT / "store-gen", OUT / "store-classes"
    shutil.rmtree(gen, ignore_errors=True)
    midlc = lazyos / "tools" / "midlc" / "midlc.py"
    if subprocess.run([sys.executable, str(midlc), "--java", str(gen), str(STORE_IDL)]).returncode:
        die("midlc --java failed on tests/package/store.midl")
    javac.compile(java_sources(gen), classes, bootclasspath=DIST / "lazyrt.jar", classpath=[api])
    return classes


def siesta_jar(store: Path, api: Path) -> Path:
    jar = OUT / "serve.jar"
    siestac = ROOT / "target" / "debug" / f"siestac{EXE}"
    path = os.pathsep.join(map(str, [DIST / "lazyrt.jar", store, api]))
    done = subprocess.run([str(siestac), "-cp", path, "-o", str(jar), str(CASES / "serve.sie")])
    if done.returncode != 0:
        die("siestac failed on tests/package/serve.sie")
    return jar


def grants(lazyos: Path, jar: Path, api: Path, app_id: str) -> tuple[int, str]:
    """`package.py --grants` on `jar` as the app `app_id`: its exit code and output."""
    cmd = [sys.executable, str(lazyos / "tools" / "lazyvm" / "package.py"), "--jar", str(jar),
           "--system-name", app_id, "--grants", "--api", str(api), "--idl", str(STORE_IDL)]
    done = subprocess.run(cmd, capture_output=True, text=True)
    return done.returncode, (done.stdout + done.stderr).replace("\r\n", "\n")


def check(name: str, got: tuple[int, str], want_code: int, want: str) -> bool:
    """Whether `got` is the exit code and output (or, for a refusal, the text) expected."""
    code, text = got
    ok = code == want_code and (text == want if want_code == 0 else want in text)
    print(f"PASS {name}" if ok else f"FAIL {name} (exit {code})\n--- want\n{want}\n--- got\n{text}")
    return ok


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--lazyos", type=Path, default=os.environ.get("LAZYOS_DIR"))
    args = parser.parse_args()
    if args.lazyos is None:
        die("pass --lazyos <LazyOS checkout> or set LAZYOS_DIR")
    api = lazy_api.build(args.lazyos)
    watch, serve = java_jar(api), siesta_jar(store_classes(args.lazyos, api), api)
    want = {n: (CASES / f"{n}.grants").read_text(encoding="utf-8") for n in ("Watch", "serve")}
    results = [
        check("Watch (Java)", grants(args.lazyos, watch, api, APP_ID), 0, want["Watch"]),
        check("serve (Siesta)", grants(args.lazyos, serve, api, APP_ID), 0, want["serve"]),
        check("serve as another app", grants(args.lazyos, serve, api, "os.lazy.other"), 1,
              "an app may serve only its own interfaces"),
    ]
    print(f"{sum(results)}/{len(results)} passed; lazy-api.jar is {api.stat().st_size:,} B")
    sys.exit(0 if all(results) else 1)


if __name__ == "__main__":
    main()
