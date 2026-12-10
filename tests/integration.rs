use sigmaos_dpkg_distaddfile as df;
use std::fs;

#[test]
fn arranges_acts_and_asserts_parse_filename_patterns() {
    // Arrange + Act + Assert: underscored artifact pattern
    let f = df::parse_filename("foo_1.0-1_amd64.deb").unwrap();
    assert_eq!(f.filename, "foo_1.0-1_amd64.deb");

    // Raw charset fallback (uppercase, tilde, etc.)
    let f2 = df::parse_filename("UPPER_1.0-1_AMD64.DEB").unwrap();
    assert_eq!(f2.filename, "UPPER_1.0-1_AMD64.DEB");
    assert!(df::parse_filename("foo?.deb").is_none());
    assert!(df::parse_filename("has space").is_none());
    assert!(df::parse_filename("").is_none());
    // underscore-split must be exactly 3 parts for pattern 1;
    // "a_b_c_d.e" falls to raw charset (underscore allowed)
    assert!(df::parse_filename("a_b_c_d.e").is_some());
}

#[test]
fn arranges_acts_and_asserts_parse_grammar() {
    // Arrange + Act + Assert: exact whitespace grammar
    let (db, w) = df::DistFiles::parse("aaa_1.0-1_all.deb s p z=1 a=2\n").unwrap();
    assert!(w.is_empty());
    assert_eq!(db.files.len(), 1);
    let f = &db.files["aaa_1.0-1_all.deb"];
    assert_eq!(f.section, "s");
    assert_eq!(f.attrs["a"], "2");

    // double space between fields → badly formed
    assert!(df::DistFiles::parse("a  b  c\n").is_err());
    // trailing space → badly formed
    assert!(df::DistFiles::parse("ok_1.0-1_all.deb s p \n").is_err());
    // extra non-attr token → badly formed
    assert!(df::DistFiles::parse("ok_1.0-1_all.deb s p k=v extra\n").is_err());
    // bad filename in list → specific error
    let e = df::DistFiles::parse("foo?.deb s p\n").unwrap_err();
    assert!(e.contains("badly formed file name"));
    // duplicate → warning, first record kept
    let (db2, w2) =
        df::DistFiles::parse("foo_1.0-1_all.deb s p\nfoo_1.0-1_all.deb s2 p2\n").unwrap();
    assert_eq!(w2.len(), 1);
    assert!(w2[0].contains("duplicate files list entry"));
    assert_eq!(db2.files["foo_1.0-1_all.deb"].section, "s");
}

#[test]
fn arranges_acts_and_asserts_add_and_render() {
    // Arrange
    let mut db = df::DistFiles::new();

    // Act + Assert: sorted output, attrs sorted by key
    db.add_file("zzz_1.0-1_all.deb", "x", "y").unwrap();
    db.add_file("aaa_1.0-1_all.deb", "a", "b").unwrap();
    let out = db.render();
    assert!(out.find("aaa").unwrap() < out.find("zzz").unwrap());

    // invalid filename rejected
    assert!(db.add_file("bad?.deb", "s", "p").is_err());
}

#[test]
fn arranges_acts_and_asserts_run_end_to_end() {
    // Arrange: dir A without control, dir B with control — sequential
    // in one test because set_current_dir is process-global.
    let base = std::env::temp_dir().join(format!("dfd-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let noctrl = base.join("noctrl");
    let ok = base.join("ok");
    fs::create_dir_all(noctrl.join("debian")).unwrap();
    fs::create_dir_all(ok.join("debian")).unwrap();
    fs::write(ok.join("debian/control"), "Package: x\n").unwrap();
    let cwd = std::env::current_dir().unwrap();

    // Act 1: missing debian/control -> cannot write error, rc 25
    std::env::set_current_dir(&noctrl).unwrap();
    let (events, code) = df::run("debian/files", "a_1.0-1_all.deb", "s", "p");
    assert_eq!(code, 25);
    assert!(events.iter().any(
        |e| matches!(e, df::Event::Error { msg, .. } if msg.contains("cannot write debian/control"))
    ));

    // Act 2: with control -> atomic write, rc 0
    std::env::set_current_dir(&ok).unwrap();
    let (events2, code2) = df::run("debian/files", "foo_1.0-1_amd64.deb", "misc", "optional");
    let written = fs::read_to_string(ok.join("debian/files")).unwrap_or_default();

    // Assert
    std::env::set_current_dir(cwd).unwrap();
    let _ = fs::remove_dir_all(&base);
    assert_eq!(code2, 0);
    assert!(events2.is_empty());
    assert_eq!(written, "foo_1.0-1_amd64.deb misc optional\n");
}

#[test]
fn arranges_acts_and_asserts_render_empty_db() {
    // Arrange
    let db = df::DistFiles::new();
    // Act
    let rendered = db.render();
    // Assert: an empty database renders to an empty string
    assert!(
        rendered.is_empty(),
        "empty DistFiles should render to empty string"
    );
}

#[test]
fn arranges_acts_and_asserts_add_one_entry_and_render() {
    // Arrange
    let mut db = df::DistFiles::new();
    // Act
    db.add_file("pkg_1.0-1_amd64.deb", "utils", "optional")
        .unwrap();
    let rendered = db.render();
    // Assert: rendered output contains the filename, section, and priority
    assert!(rendered.contains("pkg_1.0-1_amd64.deb"));
    assert!(rendered.contains("utils"));
    assert!(rendered.contains("optional"));
    assert!(
        rendered.ends_with('\n'),
        "rendered output should end with newline"
    );
}

#[test]
fn arranges_acts_and_asserts_add_duplicate_produces_warning() {
    // Arrange: parse a files list with a duplicate entry
    // Act
    let (db, warnings) =
        df::DistFiles::parse("foo_1.0-1_all.deb main optional\nfoo_1.0-1_all.deb extra required\n")
            .unwrap();
    // Assert: warning is emitted and first record is preserved
    assert_eq!(warnings.len(), 1, "expected exactly one duplicate warning");
    assert!(
        warnings[0].contains("duplicate files list entry"),
        "unexpected warning: {}",
        warnings[0]
    );
    assert_eq!(
        db.files["foo_1.0-1_all.deb"].section, "main",
        "first entry should be kept"
    );
}

#[test]
fn arranges_acts_and_asserts_binary_cli_help() {
    // Arrange
    let bin = env!("CARGO_BIN_EXE_dpkg-distaddfile");
    // Act
    let out = std::process::Command::new(bin)
        .arg("--help")
        .output()
        .unwrap();
    // Assert: exits 0 and prints usage
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        stdout.contains("Usage: dpkg-distaddfile"),
        "help output: {stdout}"
    );
}
