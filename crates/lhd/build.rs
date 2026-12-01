//! macOS: embed `Info.plist` into the `lhd` binary (`__TEXT,__info_plist`) so the calendar
//! permission request has a usage description (add-calendar-read design §4).

fn main() {
    println!("cargo:rerun-if-changed=Info.plist");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let plist =
            std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"))
                .join("Info.plist");
        println!(
            "cargo:rustc-link-arg-bin=lhd=-Wl,-sectcreate,__TEXT,__info_plist,{}",
            plist.display()
        );
    }
}
