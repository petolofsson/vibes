use super::*;
use std::{
    fs::{self as disk, Permissions},
    os::unix::fs::{PermissionsExt, symlink},
};

#[test]
fn only_safe_fields_and_project_locations() {
    assert!(identifier("reload_failed"));
    for field in ["", "one line", "key=token", "url/path", "data\n", "ç"] {
        assert!(!identifier(field));
    }
    assert_eq!(source_name("src/ui/player.rs"), "src/ui/player.rs");
    assert_eq!(
        source_name(concat!(env!("CARGO_MANIFEST_DIR"), "/src/main.rs")),
        "src/main.rs"
    );
    for path in [
        "/home/private/src/main.rs",
        "src/../private.rs",
        "src/a\n.rs",
        "library/core.rs",
    ] {
        assert_eq!(source_name(path), "external");
    }
}

#[test]
fn private_rotation_keeps_current_and_two_complete_backups() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().canonicalize().unwrap().join("vibes");
    let [log, first, second] = NAMES.map(|name| dir.join(name));
    for label in [b'a', b'b', b'c', b'd'] {
        append(&log, &[label]).unwrap();
        File::options()
            .write(true)
            .open(&log)
            .unwrap()
            .set_len(LIMIT - 1)
            .unwrap();
        append(&log, b"\n").unwrap();
        assert_eq!(disk::metadata(&log).unwrap().len(), LIMIT);
    }
    assert_eq!(disk::read_dir(&dir).unwrap().count(), 3);
    assert_eq!(disk::metadata(dir).unwrap().mode() & 0o777, 0o700);
    for (path, label) in [(log, b'd'), (first, b'c'), (second, b'b')] {
        assert_eq!(disk::metadata(&path).unwrap().mode() & 0o777, 0o600);
        let bytes = disk::read(path).unwrap();
        assert_eq!((bytes[0], bytes.last()), (label, Some(&b'\n')));
    }
}

#[test]
fn rejects_shared_paths_links_and_contention_without_modifying_files() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let dir = root.join("vibes");
    let log = dir.join(NAMES[0]);
    append(&log, b"original").unwrap();
    let reject = || assert!(append(&log, b"test").is_err());
    let lock = File::open(&dir).unwrap();
    fs::flock(&lock, FlockOperation::NonBlockingLockExclusive).unwrap();
    reject();
    drop(lock);
    for (path, mode) in [(&dir, 0o700), (&log, 0o600)] {
        disk::set_permissions(path, Permissions::from_mode(mode | 0o044)).unwrap();
        reject();
        disk::set_permissions(path, Permissions::from_mode(mode)).unwrap();
    }
    symlink(&dir, root.join("aliased")).unwrap();
    assert!(append(&root.join("aliased/vibes.log"), b"test").is_err());
    let other = root.join("other");
    disk::hard_link(&log, &other).unwrap();
    reject();
    disk::remove_file(&log).unwrap();
    symlink(&other, &log).unwrap();
    reject();
    assert_eq!(disk::read(&other).unwrap(), b"original");
}

#[test]
fn refuses_unsafe_backup_before_rotating() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().canonicalize().unwrap().join("vibes");
    let [log, first, second] = NAMES.map(|name| dir.join(name));
    append(&log, b"original").unwrap();
    File::options()
        .write(true)
        .open(&log)
        .unwrap()
        .set_len(LIMIT)
        .unwrap();
    symlink(&log, &second).unwrap();
    assert!(append(&log, b"test").is_err());
    assert_eq!(disk::metadata(log).unwrap().len(), LIMIT);
    assert!(!first.exists() && second.is_symlink());
}
