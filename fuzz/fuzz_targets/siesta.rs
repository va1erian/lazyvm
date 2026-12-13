//! The Siesta front end and the project files: any text gives a syntax
//! tree, a project, a lock or an error, never a panic, a hang or a stack
//! overflow (docs/siesta.md section 10, docs/siesta-build.md section 4).

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let _ = siesta::parse::parse_file(0, &text);
    let _ = siesta::project::manifest::parse(&text);
    let _ = siesta::project::lock::parse(&text);
});
