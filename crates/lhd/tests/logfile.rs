use std::io::Write;

use lhd::logfile::RotatingFile;

fn read(p: &std::path::Path) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

/// service-autostart "Log rotation": past the limit the log becomes `lhd.log.1`, older files
/// shift, and at most 3 old files remain.
#[test]
fn log_rotation() {
    let t = tempfile::tempdir().unwrap();
    let log = t.path().join("logs/lhd.log");
    // 10-byte lines, rotate past 25 bytes: two lines per file.
    let mut f = RotatingFile::with_limits(&log, 25, 3).unwrap();
    for i in 0..12 {
        // tracing writes each formatted event with one write call
        f.write_all(format!("line {i:04}\n").as_bytes()).unwrap();
    }
    f.flush().unwrap();
    assert_eq!(read(&log), "line 0010\nline 0011\n");
    assert_eq!(
        read(&t.path().join("logs/lhd.log.1")),
        "line 0008\nline 0009\n"
    );
    assert_eq!(
        read(&t.path().join("logs/lhd.log.2")),
        "line 0006\nline 0007\n"
    );
    assert_eq!(
        read(&t.path().join("logs/lhd.log.3")),
        "line 0004\nline 0005\n"
    );
    assert!(!t.path().join("logs/lhd.log.4").exists());
    let n = std::fs::read_dir(t.path().join("logs")).unwrap().count();
    assert_eq!(n, 4, "the log and 3 old files");
}

/// Reopening an existing log continues counting from its size.
#[test]
fn log_rotation_counts_existing_size() {
    let t = tempfile::tempdir().unwrap();
    let log = t.path().join("lhd.log");
    std::fs::write(&log, "0123456789012345678\n").unwrap();
    let mut f = RotatingFile::with_limits(&log, 25, 3).unwrap();
    f.write_all(b"next line\n").unwrap();
    f.flush().unwrap();
    assert_eq!(read(&log), "next line\n");
    assert_eq!(read(&t.path().join("lhd.log.1")), "0123456789012345678\n");
}

#[test]
fn default_limits_are_10_mib_and_3_files() {
    assert_eq!(lhd::logfile::MAX_BYTES, 10 * 1024 * 1024);
    assert_eq!(lhd::logfile::KEEP, 3);
}
