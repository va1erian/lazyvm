//! More project tests: what a review found, kept apart so each test file
//! stays under the line limit.

use std::process::{Command, Output};

use super::merge::Entries;
use super::testing::judge;
use super::{lock, manifest};

/// A finished process that succeeded and printed `stdout`. `judge` needs a
/// real exit status, which only a process gives: this test binary, asked
/// for a test that does not exist, runs nothing and exits 0.
fn printed(stdout: &[u8]) -> Output {
    let exe = std::env::current_exe().expect("the test binary");
    let mut done = Command::new(exe)
        .arg("no-test-has-this-name")
        .output()
        .expect("runs");
    assert!(done.status.success());
    done.stdout = stdout.to_vec();
    done
}

#[test]
fn project_test_output_is_compared_as_bytes() {
    assert!(judge(&printed(b"a\r\nb\n"), Some(b"a\nb\r\n")).is_ok());
    assert!(judge(&printed(b"a\n"), None).is_ok());
    assert!(judge(&printed(b"a\n"), Some(b"b\n")).is_err());
    // Two different invalid sequences are different output.
    assert!(judge(&printed(b"\xff\n"), Some(b"\xfe\n")).is_err());
}

#[test]
fn project_merge_drops_only_signatures_in_meta_inf() {
    let mut e = Entries::default();
    for name in [
        "META-INF/services/org.example.crypto.RSA",
        "META-INF/data/curve.ec",
        "META-INF/SIGNER.RSA",
        "META-INF/signer.sf",
    ] {
        e.add(name, b"x".to_vec(), "res").expect("added");
    }
    assert!(e.get("META-INF/services/org.example.crypto.RSA").is_some());
    assert!(e.get("META-INF/data/curve.ec").is_some());
    assert!(e.get("META-INF/SIGNER.RSA").is_none());
    assert!(e.get("META-INF/signer.sf").is_none());
}

#[test]
fn project_long_hostile_files_are_read_in_linear_time() {
    // Each of these took tens of seconds when duplicates were looked for
    // line against line; a set makes them instant.
    let started = std::time::Instant::now();
    let lines: String = (0..100_000).map(|i| format!("p.P{i}\n")).collect();
    let mut e = Entries::default();
    e.add("META-INF/services/x.Y", lines.clone().into_bytes(), "a.jar")
        .expect("added");
    let more = lines.replace("p.P", "q.Q") + "p.P7\r\n";
    e.add("META-INF/services/x.Y", more.into_bytes(), "b.jar")
        .expect("joined");
    let joined = e.get("META-INF/services/x.Y").expect("there");
    assert_eq!(joined.split(|&b| b == b'\n').count(), 200_001);
    let sections: String = (0..100_000).map(|i| format!("[s{i}]\n")).collect();
    assert!(manifest::parse(&sections).is_err());
    let deps: String = (0..100_000).map(|i| format!("d{i} = \"d\"\n")).collect();
    let both = format!(
        "name = \"a\"\nversion = \"1\"\n[deps]\n{deps}[test-deps]\n{}",
        deps.replace("d", "t")
    );
    assert!(manifest::parse(&both).is_ok());
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
}

#[test]
fn project_main_stays_in_the_project() {
    for main in [
        "../outside.sie",
        "src/../../x.sie",
        "/abs.sie",
        ".//src/main.sie",
        "C:/x.sie",
    ] {
        let text = format!("name = \"a\"\nversion = \"1\"\nmain = \"{main}\"\n");
        let e = manifest::parse(&text).expect_err(main);
        assert_eq!(e.line, 3, "{main}: {e:?}");
    }
    let ok = manifest::parse("name = \"a\"\nversion = \"1\"\nmain = \"./app/start.sie\"\n");
    assert_eq!(ok.expect("a project").main, "app/start.sie");
}

#[test]
fn project_lock_may_start_with_a_byte_order_mark() {
    let digest = "0".repeat(64);
    let text = format!("\u{feff}# written by hand\ngreet - 3 sha256:{digest} lib/greet.jar\n");
    assert_eq!(lock::parse(&text).expect("a lock").lines.len(), 1);
}
