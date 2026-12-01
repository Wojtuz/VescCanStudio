use std::{env, fs, path::Path};

fn main() {
    let lib = Path::new("vendor/libVescCan");
    assert!(
        lib.join("src/libVescCan/VESC_Convert.c").exists(),
        "Brak libVescCan. Uruchom: git submodule update --init"
    );
    println!("cargo:rerun-if-changed=native/bridge.c");
    println!("cargo:rerun-if-changed=vendor/libVescCan/src");
    println!("cargo:rerun-if-changed=vendor/libVescCan/include");

    let include = Path::new(&env::var("OUT_DIR").unwrap()).join("include");
    copy_headers(&lib.join("include/libVescCan"), &include.join("libVescCan"));

    cc::Build::new()
        .std("c11")
        // The library type-puns through pointers and shifts into sign bits.
        // Pin those semantics instead of patching the vendored sources.
        .flag_if_supported("-fno-strict-aliasing")
        .flag_if_supported("-fwrapv")
        .warnings(false)
        .include(include)
        .file(lib.join("src/libVescCan/VESC_Convert.c"))
        .file(lib.join("src/libVescCan/VESC_Endian.c"))
        .file("native/bridge.c")
        .compile("vesccan");
}

/// Copies the headers, turning `static const uint8_t VESC_CAN_MUX_x = y;` into
/// `#define VESC_CAN_MUX_x (y)`. Upstream initialises some of these constants
/// from each other, which is not valid C and which MSVC rejects (C2099).
///
/// Also makes the unsigned read macros really unsigned. The byte swap returns
/// a signed integer, so values with the top bit set came out negative, and
/// casting those back to unsigned (STATUS_10 control mode) is undefined
/// behaviour that differs between x86 and ARM.
fn copy_headers(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let mut text = fs::read_to_string(entry.path()).unwrap();
        if entry.file_name() == "VESC_Convert.h" {
            for bits in [16, 32, 64] {
                let read = format!("(VESC_be{bits}toh(*((uint{bits}_t*)");
                assert_eq!(text.matches(&read).count(), 1, "libVescCan zmieniło makra odczytu");
                text = text.replace(&read, &read.replacen('(', &format!("((uint{bits}_t)"), 1));
            }
        }
        let mut out = String::with_capacity(text.len());
        for line in text.lines() {
            let constant = line
                .strip_prefix("static const uint8_t VESC_CAN_MUX_")
                .and_then(|rest| rest.split_once('='))
                .and_then(|(name, value)| Some((name.trim(), value.trim().strip_suffix(';')?)));
            match constant {
                Some((name, value)) => {
                    out.push_str(&format!("#define VESC_CAN_MUX_{name} ({value})"))
                }
                None => out.push_str(line),
            }
            out.push('\n');
        }
        fs::write(to.join(entry.file_name()), out).unwrap();
    }
}
