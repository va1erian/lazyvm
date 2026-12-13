"""S10-05's package check: LazyOS's `tools/lazyvm/package.py` finds the grants of a real Java
jar and a real Siesta jar (docs/os.md, "Packaging").

    python tools/package_test.py --lazyos <LazyOS checkout>

Each app in `tests/package/` is compiled against `lazy-api.jar` (built here from the
checkout's idl/), and its `--grants` output is compared with its hand-written `.grants` file:
`Watch.java` reaches notifications through `lazy.os` and subscribes to a health topic;
`serve.sie` serves its own interface (`tests/msg/demo.midl`), publishes one of its topics,
and calls the clipboard and `healthd`.
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import javac  # noqa: E402
import lazy_api  # noqa: E402
import lazyrt  # noqa: E402
import siesta_test  # noqa: E402
from common import BUILD, DIST, EXE, ROOT, die  # noqa: E402

CASES = ROOT / "tests" / "package"
OUT = BUILD / "package-test"
DEMO_IDL = ROOT / "tests" / "msg" / "demo.midl"


def java_jar(api: Path) -> Path:
    classes = OUT / "watch-classes"
    javac.compile([CASES / "Watch.java"], classes, bootclasspath=DIST / "lazyrt.jar",
                  classpath=[api])
    return lazyrt.write_jar(classes, OUT / "Watch.jar")


def siesta_jar() -> Path:
    jar = OUT / "serve.jar"
    siestac = ROOT / "target" / "debug" / f"siestac{EXE}"
    done = subprocess.run([str(siestac), "-cp", siesta_test.compile_path(), "-o", str(jar),
                           str(CASES / "serve.sie")])
    if done.returncode != 0:
        die("siestac failed on tests/package/serve.sie")
    return jar


def grants(lazyos: Path, jar: Path, api: Path, idl: list[Path]) -> str:
    cmd = [sys.executable, str(lazyos / "tools" / "lazyvm" / "package.py"), "--jar", str(jar),
           "--system-name", "os.lazy.packagetest", "--grants", "--api", str(api)]
    for path in idl:
        cmd += ["--idl", str(path)]
    done = subprocess.run(cmd, capture_output=True, text=True)
    if done.returncode != 0:
        die(f"package.py failed on {jar.name}:\n{done.stderr}")
    return done.stdout.replace("\r\n", "\n")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--lazyos", type=Path, default=os.environ.get("LAZYOS_DIR"))
    args = parser.parse_args()
    if args.lazyos is None:
        die("pass --lazyos <LazyOS checkout> or set LAZYOS_DIR")
    api = lazy_api.build(args.lazyos)
    cases = [("Watch", java_jar(api), []), ("serve", siesta_jar(), [DEMO_IDL])]
    failed = 0
    for name, jar, idl in cases:
        want = (CASES / f"{name}.grants").read_text(encoding="utf-8")
        got = grants(args.lazyos, jar, api, idl)
        if got == want:
            print(f"PASS {name} ({jar.name}, {jar.stat().st_size:,} B)")
        else:
            failed += 1
            print(f"FAIL {name}\n--- want\n{want}--- got\n{got}")
    print(f"{len(cases) - failed}/{len(cases)} passed; lazy-api.jar is {api.stat().st_size:,} B")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
