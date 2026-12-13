use super::*;

const JAR: &[u8] = include_bytes!("../../tests/fixtures/sample.jar");
const CLASS: &[u8] = include_bytes!("../../tests/fixtures/Sample.class");

fn jar() -> Jar {
    Jar::open(JAR).unwrap_or_else(|e| panic!("fixture jar should open: {e}"))
}

#[test]
fn reads_stored_and_deflated_entries() {
    let jar = jar();
    assert_eq!(
        jar.read("Sample.class").ok().flatten().as_deref(),
        Some(CLASS)
    );
    assert_eq!(
        jar.read("stored.txt").ok().flatten().as_deref(),
        Some(&b"stored entry\n"[..])
    );
    assert!(jar.read("missing").is_ok_and(|e| e.is_none()));
}

#[test]
fn parses_the_manifest() {
    let jar = jar();
    let text = jar
        .read("META-INF/MANIFEST.MF")
        .ok()
        .flatten()
        .unwrap_or_default();
    let attrs = manifest_attributes(&String::from_utf8_lossy(&text)).unwrap_or_default();
    let main = attrs
        .iter()
        .find(|(k, _)| k == "Main-Class")
        .map(|(_, v)| v.as_str());
    assert_eq!(main, Some("app.VeryLongPackageName.Main"));
}

#[test]
fn crc32_known_value() {
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
}

#[test]
fn corrupted_archives_are_errors_not_panics() {
    for len in 0..JAR.len() {
        let _ = Jar::open(&JAR[..len]).map(|j| j.read("Sample.class"));
    }
    let mut x: u64 = 0x2545_f491_4f6c_dd1d;
    for _ in 0..5000 {
        let mut data = JAR.to_vec();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let i = (x as usize) % data.len();
        data[i] = (x >> 32) as u8;
        if let Ok(j) = Jar::open(data) {
            for n in j.names().to_vec() {
                let _ = j.read(&n);
            }
        }
    }
}

#[test]
fn reads_back_what_stored_writes() {
    let entries = vec![
        ("demo/Hello.class".to_string(), CLASS.to_vec()),
        ("empty.txt".to_string(), Vec::new()),
        ("caf\u{e9}.txt".to_string(), b"utf-8 name".to_vec()),
    ];
    let bytes = stored(&entries, Some("demo.Hello")).unwrap_or_default();
    let jar = Jar::open(bytes).unwrap_or_else(|e| panic!("written jar should open: {e}"));
    for (name, data) in &entries {
        assert_eq!(
            jar.read(name).ok().flatten().as_deref(),
            Some(&data[..]),
            "{name}"
        );
    }
    let manifest = jar
        .read("META-INF/MANIFEST.MF")
        .ok()
        .flatten()
        .unwrap_or_default();
    let attrs = manifest_attributes(&String::from_utf8_lossy(&manifest)).unwrap_or_default();
    assert!(attrs.contains(&("Main-Class".to_string(), "demo.Hello".to_string())));
}

#[test]
fn stored_refuses_too_many_entries() {
    let entries: Vec<(String, Vec<u8>)> =
        (0..0xffff).map(|i| (format!("{i}"), Vec::new())).collect();
    assert!(stored(&entries, None).is_none());
    assert!(stored(&entries[1..], None).is_some());
}

#[test]
fn an_installed_api_jar_ends_the_class_path() {
    let dir = std::env::temp_dir().join(format!("lazyvm-api-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("temp dir: {e}"));
    let rt = vec![dir.join("lazyrt.jar")];
    let app = dir.join("app.jar");
    let cp = vec![app.clone()];
    assert_eq!(super::with_installed_api(&rt, &cp), cp);
    std::fs::write(dir.join("lazy-api.jar"), b"").unwrap_or_else(|e| panic!("api jar: {e}"));
    let api = dir.join("lazy-api.jar");
    assert_eq!(
        super::with_installed_api(&rt, &cp),
        vec![app.clone(), api.clone()]
    );
    assert_eq!(
        super::with_installed_api(&rt, &[api.clone(), app.clone()]),
        vec![api, app]
    );
    assert_eq!(super::with_installed_api(&[dir.join("classes")], &cp), cp);
    let _ = std::fs::remove_dir_all(&dir);
}
