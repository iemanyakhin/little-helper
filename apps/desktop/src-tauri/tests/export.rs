//! chat-diagrams "Export saved to Downloads": the file side of `save_export`.

use lh_desktop::export_cmd::{safe_name, save_in};

/// chat-diagrams "Export saved to Downloads".
#[test]
fn export_saved_to_downloads() {
    let home = tempfile::tempdir().unwrap();
    let dir = lh_platform::paths::downloads_dir(home.path());
    let a = save_in(&dir, "plan.svg", "<svg/>", false).unwrap();
    let b = save_in(&dir, "plan.svg", "<svg/>", false).unwrap();
    assert_eq!(a, dir.join("plan.svg"));
    assert_eq!(b, dir.join("plan (2).svg"));
    assert_eq!(std::fs::read_to_string(&b).unwrap(), "<svg/>");
    // PNG as a data URL
    let png = save_in(
        &dir,
        "Гант: проект.PNG",
        "data:image/png;base64,iVBORw0KGgo=",
        true,
    )
    .unwrap();
    assert_eq!(png, dir.join("Гант  проект.png".replace("  ", " ")));
    assert_eq!(std::fs::read(&png).unwrap()[..4], [0x89, b'P', b'N', b'G']);
    // refused: other extensions, no extension, bad base64; paths are reduced to the name
    assert_eq!(
        save_in(&dir, "x.exe", "MZ", false).unwrap_err().code,
        "invalid_request"
    );
    assert!(save_in(&dir, "plan", "x", false).is_err());
    assert!(save_in(&dir, "a.png", "%%%", true).is_err());
    assert_eq!(
        safe_name("../../etc/evil.svg").unwrap(),
        ("evil".into(), "svg".into())
    );
    assert_eq!(safe_name(".svg").unwrap().0, "diagram");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
}
