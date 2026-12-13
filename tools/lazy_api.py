"""Build lazy-api.jar: LazyOS's interfaces as LazyVM classes (plan-2 S10-01, docs/msg.md section 8).

LazyOS's `midlc --java` generates the classes of every `.midl` under its `idl/` (its
conformance corpus aside); javac compiles them, with `lazy.os` (java/lazyapi), against lazyrt.jar into
`dist/lazy-api.jar`. The jar is not part of lazyrt.jar and does not count against D14.

Three checks run on every build:
- no author-facing signature of a generated class (codecs aside) names a `lazy.internal` type
  (`check_rules.leaks`, the gate `tools/check_rules.py` runs on `tests/msg/gen`);
- `siestac check` compiles a file that imports every generated package and names every
  client's `INTERFACE`, with no diagnostic;
- the jar's size is printed, for S10-05's report.

    python tools/lazy_api.py --lazyos <LazyOS checkout>
"""

from __future__ import annotations

import argparse
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check_rules  # noqa: E402
import javac  # noqa: E402
import lazyrt  # noqa: E402
from common import BUILD, DIST, EXE, LAZYAPI_SRC, ROOT, die, java_sources  # noqa: E402

WORK = BUILD / "lazy-api"
JAR = DIST / "lazy-api.jar"
CLIENT = re.compile(r"^\s*public static final String INTERFACE = ", re.M)
PUBLIC = re.compile(r"^public (final |abstract )?(class|interface|enum) ", re.M)


def generate(lazyos: Path, src: Path) -> list[Path]:
    """Every `.java` midlc writes for LazyOS's `idl/*.midl`, all in one run (an interface may
    name another file's)."""
    idls = sorted((lazyos / "idl").glob("*.midl"))
    if not idls:
        die(f"{lazyos / 'idl'} holds no .midl")
    shutil.rmtree(src, ignore_errors=True)
    midlc = lazyos / "tools" / "midlc" / "midlc.py"
    done = subprocess.run([sys.executable, str(midlc), "--java", str(src), *map(str, idls)],
                          stdin=subprocess.DEVNULL, capture_output=True, text=True)
    if done.returncode != 0:
        die(f"midlc --java failed:\n{done.stderr}")
    return sorted(src.rglob("*.java"))


def leaks(sources: list[Path], src: Path) -> list[str]:
    """Author-facing signatures that name a runtime type."""
    errors = []
    for path in sources:
        if path.stem.endswith("Codec"):
            continue
        for line in check_rules.leaks(path):
            errors.append(f"{path.relative_to(src).as_posix()}:{line}")
    return errors


def check_source(trees: list[tuple[list[Path], Path]]) -> str:
    """A Siesta file importing every package of the jar and naming every public class (siestac
    does not report a wildcard import of a package it cannot find, so each is named), and each
    client's INTERFACE. `trees` holds each source tree's files with its root."""
    named = [(".".join([*path.parent.relative_to(root).parts, path.stem]), path)
             for sources, root in trees for path in sources]
    packages = sorted({name.rsplit(".", 1)[0] for name, _ in named})
    lines = [f"import {package}.*;" for package in packages] + [""]
    for name, path in named:
        text = path.read_text(encoding="utf-8")
        if not PUBLIC.search(text):
            continue
        lines.append(f"System.out.println({name}.class.getName());")
        if CLIENT.search(text):
            lines.append(f"System.out.println({name}.INTERFACE);")
    return "\n".join(lines) + "\n"


def siestac_check(sie: Path, jar: Path) -> None:
    if subprocess.run(["cargo", "build", "-q", "-p", "siesta"], cwd=ROOT).returncode != 0:
        die("cargo build -p siesta failed")
    siestac = ROOT / "target" / "debug" / f"siestac{EXE}"
    path = os.pathsep.join([str(DIST / "lazyrt.jar"), str(jar)])
    done = subprocess.run([str(siestac), "check", "-cp", path, str(sie)], capture_output=True)
    out = (done.stdout + done.stderr).decode("utf-8", "replace").strip()
    if done.returncode != 0 or out:
        die(f"siestac check of {sie} failed:\n{out}")


def build(lazyos: Path) -> Path:
    """Generate, compile and check `lazy-api.jar` from `lazyos`'s idl/; returns the jar."""
    if not (lazyos / "tools" / "midlc" / "midlc.py").is_file():
        die(f"{lazyos} is not a LazyOS checkout with tools/midlc/midlc.py")
    lazyrt.build()  # the jar compiles against this tree's lazyrt, never a stale one
    src, classes = WORK / "src", WORK / "classes"
    sources = generate(lazyos, src)
    found = leaks(sources, src)
    if found:
        die("generated signatures name lazy.internal types:\n  " + "\n  ".join(found))
    shutil.rmtree(classes, ignore_errors=True)
    os_sources = java_sources(LAZYAPI_SRC)  # lazy.os, on the generated clients
    javac.compile(sources + os_sources, classes, bootclasspath=DIST / "lazyrt.jar")
    lazyrt.write_jar(classes, JAR)
    sie = WORK / "ImportsAll.sie"
    text = check_source([(sources, src), (os_sources, LAZYAPI_SRC)])
    sie.write_text(text, encoding="utf-8", newline="\n")
    siestac_check(sie, JAR)
    packages = len({p.parent for p in sources})
    print(f"lazy_api: {JAR.relative_to(ROOT)}, {JAR.stat().st_size:,} bytes, "
          f"{len(sources)} classes in {packages} packages; siestac check clean")
    return JAR


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--lazyos", type=Path, default=os.environ.get("LAZYOS_DIR"))
    args = parser.parse_args()
    if args.lazyos is None:
        die("pass --lazyos <LazyOS checkout> or set LAZYOS_DIR")
    build(args.lazyos)

if __name__ == "__main__":
    main()
