//! `cargo test -p siesta project`: the readers, the lock check, the
//! dependency walk and the jar merge, none of which needs `lazyrt.jar`.

use std::path::PathBuf;

use super::graph;
use super::lock::{self, Lock, LockLine};
use super::manifest::{self, DepKind};
use super::merge::Entries;
use super::toml;

const FULL: &str = r#"# A project with every key.
name = "org.example.notes"     # reverse-DNS
version = "1.2.0"
main = "src/app.sie"
vm = "lazyvm-ui"
repos = ["https://repo.example.org/maven2", ]

[deps]
"org.tinylog:tinylog-api" = "2.4.1"
shared = "../shared"
legacy = "lib/legacy.jar"
"spaced" = "lib/with space.jar"

[test-deps]
checks = "lib\\checks.jar"
"#;

#[test]
fn project_toml_accepts_the_documented_file() {
    let p = manifest::parse(FULL).expect("accepted");
    assert_eq!(p.name, "org.example.notes");
    assert_eq!(p.version, "1.2.0");
    assert_eq!(p.main, "src/app.sie");
    assert!(p.main_given);
    assert_eq!(p.vm, "lazyvm-ui");
    assert_eq!(p.repos, ["https://repo.example.org/maven2"]);
    let kinds: Vec<_> = p
        .deps
        .iter()
        .map(|d| (d.name.as_str(), d.kind.clone()))
        .collect();
    assert_eq!(
        kinds,
        [
            (
                "org.tinylog:tinylog-api",
                DepKind::Repo {
                    version: "2.4.1".into()
                }
            ),
            ("shared", DepKind::Dir("../shared".into())),
            ("legacy", DepKind::Jar("lib/legacy.jar".into())),
            ("spaced", DepKind::Jar("lib/with space.jar".into())),
        ]
    );
    assert_eq!(p.test_deps[0].kind, DepKind::Jar("lib/checks.jar".into()));
    assert_eq!(p.test_deps[0].line, 15);
}

#[test]
fn project_toml_defaults() {
    let p = manifest::parse("name = \"a\"\r\nversion = \"1\"\r\n").expect("accepted");
    assert_eq!(p.main, "src/main.sie");
    assert!(!p.main_given);
    assert_eq!(p.vm, "lazyvm");
    assert!(p.deps.is_empty() && p.test_deps.is_empty() && p.repos.is_empty());
}

#[test]
fn project_toml_escapes() {
    let doc = toml::parse(r#"k = "a\"b\\c\td\u00e9\U0001F600""#).expect("accepted");
    assert_eq!(
        doc.sections[0].entries[0].value,
        toml::Value::Str("a\"b\\c\td\u{e9}\u{1F600}".into())
    );
}

/// Each refused file, the line its error names, and part of the message.
const REFUSED: &[(&str, usize, &str)] = &[
    ("version = \"1\"\n", 0, "`name` is required"),
    ("name = \"a\"\n", 0, "`version` is required"),
    ("name = \"a\"\nversion = 1\n", 2, "expected a string"),
    ("name = \"a\"\nversion = true\n", 2, "expected a string"),
    ("name = \"a\"\nversion = '1'\n", 2, "literal strings"),
    ("name = \"a\"\nversion = \"\"\"1\"\"\"\n", 2, "multi-line"),
    ("name = \"a\"\nversion = \"1\n", 2, "unterminated"),
    ("name = \"a\"\nversion = \"1\" x\n", 2, "after the value"),
    ("name = \"a\"\nname = \"b\"\n", 2, "appears twice"),
    ("name = \"a\"\n\"name\" = \"b\"\n", 2, "appears twice"),
    (
        "name = \"a\"\nversion = \"1\"\nnmae = \"x\"\n",
        3,
        "unknown key `nmae`",
    ),
    (
        "name = \"a\"\nversion = \"1\"\n[dep]\n",
        3,
        "unknown section [dep]",
    ),
    (
        "name = \"a\"\nversion = \"1\"\n[deps]\n[deps]\n",
        4,
        "appears twice",
    ),
    (
        "name = \"a\"\nversion = \"1\"\n[deps.x]\n",
        3,
        "dotted keys",
    ),
    ("a.b = \"1\"\n", 1, "dotted keys"),
    (
        "name = \"a\"\nversion = \"1\"\nrepos = [\"https://x\",\n\"https://y\"]\n",
        3,
        "end on its line",
    ),
    (
        "name = \"a\"\nversion = \"1\"\nrepos = [\"https://x\" \"https://y\"]\n",
        3,
        "`,` or `]`",
    ),
    (
        "name = \"a\"\nversion = \"1\"\nrepos = [\"http://x\"]\n",
        3,
        "not https",
    ),
    (
        "name = \"a\"\nversion = \"1\"\nrepos = \"https://x\"\n",
        3,
        "list of strings",
    ),
    ("name = [\"a\"]\n", 1, "not a list"),
    ("name = \"../a\"\nversion = \"1\"\n", 1, "bad value"),
    ("name = \"a/b\"\nversion = \"1\"\n", 1, "bad value"),
    ("name = \"a\"\nversion = \"1 2\"\n", 2, "bad value"),
    (
        "name = \"a\"\nversion = \"1\"\nvm = \"cmd.exe\"\n",
        3,
        "bad value",
    ),
    (
        "name = \"a\"\nversion = \"1\"\n[deps]\n\"a:b:c\" = \"1\"\n",
        4,
        "not group:name",
    ),
    (
        "name = \"a\"\nversion = \"1\"\n[deps]\n\"a b\" = \"x.jar\"\n",
        4,
        "not a valid dependency",
    ),
    (
        "name = \"a\"\nversion = \"1\"\n[deps]\nx = \"\"\n",
        4,
        "bad value",
    ),
    (
        "name = \"a\"\nversion = \"1\"\n[deps]\nx = \"a.jar\"\n[test-deps]\nx = \"b.jar\"\n",
        6,
        "in [deps] already",
    ),
    (
        "name = \"a\"\nversion = \"1\"\n[deps]\nx = { path = \"a\" }\n",
        4,
        "expected a string",
    ),
    (
        "name = \"a\"\nversion = \"1\"\nx = \"\\q\"\n",
        3,
        "unknown escape",
    ),
    (
        "name = \"a\"\nversion = \"1\"\nx = \"\\uD800\"\n",
        3,
        "not a character",
    ),
    (
        "name = \"a\"\nversion = \"1\"\nx = \"\\u12\"\n",
        3,
        "hex digits",
    ),
    (
        "name = \"a\"\nversion = \"1\" # \u{1}\n",
        2,
        "control character",
    ),
    ("name = \"a\"\n= \"1\"\n", 2, "expected a key"),
    ("name \"a\"\n", 1, "`=`"),
    ("[deps\n", 1, "`]`"),
];

#[test]
fn project_toml_refusals_name_their_line() {
    for (text, line, part) in REFUSED {
        let e = manifest::parse(text).expect_err(text);
        assert_eq!(e.line, *line, "{text:?}: {e:?}");
        assert!(e.message.contains(part), "{text:?}: {e:?}");
    }
}

#[test]
fn project_toml_insert_keeps_the_file() {
    let text = "name = \"a\" # mine\nversion = \"1\"\n\n[deps]\nx = \"x.jar\"\n\n[test-deps]\n";
    let out = toml::insert(text, "deps", "org.y", "lib/y.jar").expect("inserted");
    assert_eq!(
        out,
        "name = \"a\" # mine\nversion = \"1\"\n\n[deps]\nx = \"x.jar\"\n\"org.y\" = \"lib/y.jar\"\n\n[test-deps]\n"
    );
    let out = toml::insert(&out, "test-deps", "t", "t\\\".jar").expect("inserted");
    assert!(
        out.ends_with("[test-deps]\nt = \"t\\\\\\\".jar\"\n"),
        "{out}"
    );
    let p = manifest::parse(&out).expect("still a project");
    assert_eq!(p.test_deps[0].kind, DepKind::Jar("t/\".jar".into()));
    // A section that ends the file with no line break, in a CRLF file.
    let open = toml::insert(
        "name = \"a\"\r\nversion = \"1\"\r\n[deps]",
        "deps",
        "z",
        "z",
    )
    .expect("inserted");
    assert_eq!(
        open,
        "name = \"a\"\r\nversion = \"1\"\r\n[deps]\r\nz = \"z\"\r\n"
    );
    let open = toml::insert("name = \"a\"\n[deps]\nx = \"x\"", "deps", "z", "z").expect("inserted");
    assert_eq!(open, "name = \"a\"\n[deps]\nx = \"x\"\nz = \"z\"\n");
    let bare = toml::insert("name = \"a\"\r\nversion = \"1\"", "deps", "z", "z").expect("inserted");
    assert_eq!(
        bare,
        "name = \"a\"\r\nversion = \"1\"\r\n\r\n[deps]\r\nz = \"z\"\r\n"
    );
}

fn sample_lock() -> Lock {
    let mut l = Lock::default();
    l.set(LockLine::of(
        "legacy",
        None,
        b"jar bytes",
        "lib/with space.jar",
    ));
    l.set(LockLine::of(
        "org.t:api",
        Some("2.4.1"),
        b"other",
        "https://repo.example.org/org/t/api/2.4.1/api-2.4.1.jar",
    ));
    l
}

#[test]
fn project_lock_round_trip() {
    let l = sample_lock();
    let text = l.render();
    assert!(text.contains("\nlegacy - 9 sha256:"));
    let back = lock::parse(&text).expect("parsed");
    assert_eq!(back.get("legacy"), l.get("legacy"));
    assert_eq!(back.get("org.t:api"), l.get("org.t:api"));
    assert_eq!(back.render(), text);
    assert_eq!(
        back.get("legacy").map(|x| x.source.as_str()),
        Some("lib/with space.jar")
    );
}

#[test]
fn project_lock_refusals_name_their_line() {
    let good = format!("a - 1 sha256:{} lib/a.jar", "0".repeat(64));
    let cases = [
        (format!("# c\n\n{good}\n{good}\n"), 4, "locked twice"),
        ("a - 1\n".to_string(), 1, "expected"),
        (
            format!("a - x sha256:{} p\n", "0".repeat(64)),
            1,
            "not a number",
        ),
        (
            format!("a - 99999999999999999999 sha256:{} p\n", "0".repeat(64)),
            1,
            "too large",
        ),
        (format!("a - 1 sha256:{} p\n", "A".repeat(64)), 1, "hex"),
        (format!("a - 1 sha1:{} p\n", "0".repeat(64)), 1, "hex"),
        (format!("a - 1 sha256:{} p\n", "0".repeat(63)), 1, "hex"),
        (
            format!("../a - 1 sha256:{} p\n", "0".repeat(64)),
            1,
            "not a dependency name",
        ),
        (
            format!("a  - 1 sha256:{} p\n", "0".repeat(64)),
            1,
            "expected",
        ),
    ];
    for (text, line, part) in cases {
        let e = lock::parse(&text).expect_err(&text);
        assert_eq!(e.line, line, "{text:?}: {e:?}");
        assert!(e.message.contains(part), "{text:?}: {e:?}");
    }
}

#[test]
fn project_changed_jar_is_refused() {
    let l = sample_lock();
    let src = "lib/with space.jar";
    assert!(lock::check(&l, "legacy", src, b"jar bytes").is_ok());
    let e = lock::check(&l, "legacy", src, b"jar bytez").expect_err("refused");
    let want = l
        .get("legacy")
        .map(|x| x.sha256.clone())
        .unwrap_or_default();
    let got = super::sha256::hex_digest(b"jar bytez");
    assert!(
        e.contains("`legacy`") && e.contains(&want) && e.contains(&got),
        "{e}"
    );
    let e = lock::check(&l, "legacy", src, b"jar bytes!").expect_err("size differs");
    assert!(e.contains("10 bytes") && e.contains("9 bytes"), "{e}");
    let e = lock::check(&l, "missing", "lib/m.jar", b"x").expect_err("no line");
    assert!(e.contains("siestac add lib/m.jar"), "{e}");
    let e = lock::check(&l, "legacy", "lib/other.jar", b"jar bytes").expect_err("moved");
    assert!(e.contains("siestac add lib/other.jar"), "{e}");
}

/// A fresh directory for one test; tests run in parallel.
fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("siesta-project-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("scratch dir");
    d
}

fn project(dir: &PathBuf, name: &str, deps: &[(&str, &str)]) {
    std::fs::create_dir_all(dir).expect("dir");
    let mut text = format!("name = \"{name}\"\nversion = \"1\"\n[deps]\n");
    for (k, v) in deps {
        text.push_str(&format!("{k} = \"{v}\"\n"));
    }
    std::fs::write(dir.join("siesta.toml"), text).expect("write");
}

#[test]
fn project_dependency_cycles_are_refused() {
    let d = scratch("cycle");
    project(&d.join("a"), "a", &[("b", "../b")]);
    project(&d.join("b"), "b", &[("a", "../a")]);
    let e = graph::plan(&d.join("a"), false).expect_err("a cycle");
    assert_eq!(e, "dependency cycle: a -> b -> a");
    project(&d.join("self"), "self", &[("me", ".")]);
    let e = graph::plan(&d.join("self"), false).expect_err("a self-dependency");
    assert_eq!(e, "dependency cycle: self -> self");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn project_diamond_is_built_once_in_order() {
    let d = scratch("diamond");
    project(
        &d.join("app"),
        "app",
        &[("l", "../left"), ("r", "../right")],
    );
    project(&d.join("left"), "left", &[("base", "../base")]);
    project(&d.join("right"), "right", &[("base", "../base")]);
    project(&d.join("base"), "base", &[]);
    let plan = graph::plan(&d.join("app"), false).expect("no cycle");
    let names: Vec<&str> = plan.iter().map(|n| n.project.name.as_str()).collect();
    assert_eq!(names, ["base", "left", "right", "app"]);
    assert_eq!(plan[3].dirs.get("l"), Some(&1));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn project_jar_merge_rules() {
    let first = classfile::jar::stored(
        &[
            ("A.class".into(), b"first".to_vec()),
            ("META-INF/services/x.Y".into(), b"a.One".to_vec()),
            ("META-INF/SIGNER.SF".into(), b"sig".to_vec()),
            ("META-INF/signer.rsa".into(), b"sig".to_vec()),
        ],
        Some("Main"),
    )
    .expect("jar");
    let second = classfile::jar::stored(
        &[
            ("A.class".into(), b"first".to_vec()),
            ("B.class".into(), b"b".to_vec()),
            ("module-info.class".into(), b"second".to_vec()),
            ("res.txt".into(), b"theirs".to_vec()),
            ("META-INF/services/x.Y".into(), b"a.One\r\nb.Two\n".to_vec()),
        ],
        None,
    )
    .expect("jar");
    let mut e = Entries::default();
    e.add("res.txt", b"mine".to_vec(), "res").expect("added");
    e.add("module-info.class", b"first".to_vec(), "src")
        .expect("added");
    e.add_jar(&first, "first.jar").expect("merged");
    e.add_jar(&second, "second.jar").expect("merged");
    assert_eq!(e.get("A.class"), Some(&b"first"[..]));
    assert_eq!(e.get("res.txt"), Some(&b"mine"[..]), "first wins");
    assert_eq!(e.get("module-info.class"), Some(&b"first"[..]));
    let clash = e
        .add("A.class", b"other".to_vec(), "third.jar")
        .expect_err("two classes of one name");
    assert!(
        clash.contains("first.jar") && clash.contains("third.jar"),
        "{clash}"
    );
    assert_eq!(e.get("B.class"), Some(&b"b"[..]));
    assert_eq!(e.get("META-INF/services/x.Y"), Some(&b"a.One\nb.Two\n"[..]));
    assert_eq!(e.get("META-INF/SIGNER.SF"), None);
    assert_eq!(e.get("META-INF/signer.rsa"), None);
    assert_eq!(e.get("META-INF/MANIFEST.MF"), None);
    let jar = e.jar(Some("app.Main")).expect("jar");
    assert_eq!(jar, e.jar(Some("app.Main")).expect("jar"), "same bytes");
    let back = classfile::jar::Jar::open(jar).expect("readable");
    assert_eq!(
        back.names(),
        [
            "META-INF/MANIFEST.MF",
            "A.class",
            "B.class",
            "META-INF/services/x.Y",
            "module-info.class",
            "res.txt"
        ]
    );
    assert!(
        e.add_jar(b"not a jar", "bad.jar")
            .expect_err("refused")
            .starts_with("bad.jar: ")
    );
}

/// Cut and corrupted copies of good files: every reader returns, never panics.
#[test]
fn project_readers_never_panic() {
    let lock_text = sample_lock().render();
    for sample in [FULL, lock_text.as_str()] {
        let bytes = sample.as_bytes();
        for cut in 0..=bytes.len() {
            feed(&bytes[..cut]);
        }
        for i in 0..bytes.len() {
            for b in [0u8, b'"', b'[', b']', b'\\', b'=', b'\n', b' ', 0xff, b':'] {
                let mut m = bytes.to_vec();
                m[i] = b;
                feed(&m);
            }
        }
    }
}

fn feed(bytes: &[u8]) {
    let text = String::from_utf8_lossy(bytes);
    let _ = toml::parse(&text);
    let _ = manifest::parse(&text);
    let _ = lock::parse(&text);
    let _ = toml::insert(&text, "deps", "k", "v");
}
