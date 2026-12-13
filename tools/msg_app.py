"""Build an app that uses LazyOS's Messenger (docs/os.md): Java or Siesta sources, plus the
interfaces it serves itself (`*.midl` beside them), into one jar for `lazyvm[-ui] -jar`.

    python tools/msg_app.py samples/siesta/healthwatch --lazyos <LazyOS checkout>
    python tools/msg_app.py samples/healthcheck --idl samples/siesta/healthwatch/status.midl

LazyOS's `midlc --java` writes the app's own interfaces' classes, which go into the jar
(`lazy-api.jar` holds only LazyOS's). The sources compile against `lazyrt.jar` and
`lazy-api.jar`, which the installed VM puts on every program's class path. The jar is
`dist/apps/<folder>.jar`; its main class is the folder's name, capitalised (a Siesta app's
first file is the folder's name).
"""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import javac  # noqa: E402
import lazy_api  # noqa: E402
import lazyrt  # noqa: E402
from common import BUILD, DIST, EXE, ROOT, die, java_sources  # noqa: E402

OUT = DIST / "apps"


def own_classes(lazyos: Path, idl: list[Path], api: Path, work: Path) -> Path:
    """The app's own interfaces, generated and compiled; an empty folder without any."""
    gen, classes = work / "gen", work / "classes"
    for d in (gen, classes):
        shutil.rmtree(d, ignore_errors=True)
    classes.mkdir(parents=True)
    if idl:
        midlc = lazyos / "tools" / "midlc" / "midlc.py"
        done = subprocess.run([sys.executable, str(midlc), "--java", str(gen), *map(str, idl)])
        if done.returncode != 0:
            die(f"midlc --java failed on {', '.join(map(str, idl))}")
        javac.compile(java_sources(gen), classes, bootclasspath=DIST / "lazyrt.jar",
                      classpath=[api])
    return classes


def siesta(sources: list[Path], classes: Path, api: Path, work: Path) -> None:
    """siestac the sources, the folder's own file first, and add its classes to `classes`."""
    jar = work / "siesta.jar"
    siestac = ROOT / "target" / "debug" / f"siestac{EXE}"
    path = os.pathsep.join(map(str, [DIST / "lazyrt.jar", classes, api]))
    if subprocess.run([str(siestac), "-cp", path, "-o", str(jar), *map(str, sources)]).returncode:
        die("siestac failed")
    with zipfile.ZipFile(jar) as z:
        for name in z.namelist():
            if name.endswith(".class"):
                (classes / name).parent.mkdir(parents=True, exist_ok=True)
                (classes / name).write_bytes(z.read(name))


def build(folder: Path, lazyos: Path, idl: list[Path], attributes: tuple[str, ...] = ()) -> Path:
    """Build the app in `folder`, with `attributes` added to its manifest; returns its jar."""
    api = lazy_api.build(lazyos)  # lazyrt and siestac too
    work = BUILD / "msg-app" / folder.name
    idl = sorted(folder.glob("*.midl")) + idl
    classes = own_classes(lazyos, idl, api, work)
    main = folder.name[:1].upper() + folder.name[1:]
    sie = sorted(folder.glob("*.sie"), key=lambda p: (p.stem != folder.name, p.name))
    java = sorted(folder.glob("*.java"))
    if sie:
        siesta(sie, classes, api, work)
    if java:
        javac.compile(java, classes, bootclasspath=DIST / "lazyrt.jar", classpath=[api, classes])
    if not (classes / f"{main}.class").is_file():
        die(f"{folder} has no main class {main}")
    return lazyrt.write_jar(classes, OUT / f"{folder.name}.jar", main_class=main,
                            attributes=attributes)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("folder", type=Path, help="the app's sources")
    parser.add_argument("--lazyos", type=Path, default=os.environ.get("LAZYOS_DIR"))
    parser.add_argument("--idl", type=Path, action="append", default=[],
                        help="another app's interface this one calls (repeatable)")
    args = parser.parse_args()
    if args.lazyos is None:
        die("pass --lazyos <LazyOS checkout> or set LAZYOS_DIR")
    jar = build(args.folder.resolve(), args.lazyos, [p.resolve() for p in args.idl])
    print(f"{jar.relative_to(ROOT)}: {jar.stat().st_size:,} B")


if __name__ == "__main__":
    main()
