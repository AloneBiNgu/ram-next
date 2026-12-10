use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use ram_core::{
    account::{Account, Secret},
    store::{MASTER_PASSWORD_MIN, MasterKey, Mode, Store},
};

/// Per-test directory under %TEMP%, removed when the test ends (pass or panic).
struct Tmp(PathBuf);

impl Tmp {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ram-core-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn store(&self) -> PathBuf {
        self.0.join("accounts.dat")
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn account(id: u64, name: &str) -> Account {
    let mut a = Account::new(id, name, Secret::new(format!("FAKE_COOKIE_{id}")));
    a.alias = format!("alias {id}");
    a.fields.insert("SavedPlaceId".into(), "123".into());
    a
}

fn bak(path: &Path) -> PathBuf {
    path.with_extension("dat.bak")
}

#[test]
fn missing_file_opens_empty_dpapi_store() {
    let tmp = Tmp::new("missing");
    let path = tmp.store();
    let store = Store::open(&path, None).unwrap();
    assert!(store.list().is_empty());
    assert_eq!(store.mode(), Mode::Dpapi);
    assert!(!path.exists());
}

#[test]
fn dpapi_round_trip() {
    let tmp = Tmp::new("dpapi");
    let path = tmp.store();
    let mut store = Store::open(&path, None).unwrap();
    store.upsert(account(1, "one"));
    store.upsert(account(2, "two"));
    store.save().unwrap();

    let raw = fs::read(&path).unwrap();
    assert!(
        !String::from_utf8_lossy(&raw).contains("FAKE_COOKIE"),
        "cookies must not be on disk in clear"
    );

    let back = Store::open(&path, None).unwrap();
    assert_eq!(back.mode(), Mode::Dpapi);
    assert_eq!(back.list(), store.list());
    assert_eq!(back.list()[0].cookie.expose(), "FAKE_COOKIE_1");
}

#[test]
fn password_round_trip_and_wrong_password() {
    let tmp = Tmp::new("password");
    let path = tmp.store();
    let mut store = Store::open(&path, None).unwrap();
    store.upsert(account(7, "seven"));
    store.set_mode(Some(MasterKey::derive("correct horse").unwrap()));
    store.save().unwrap();

    assert_eq!(Store::open(&path, None).unwrap_err().code, "store_locked");
    assert_eq!(
        Store::open(&path, Some("nope")).unwrap_err().code,
        "store_wrong_password"
    );

    let mut back = Store::open(&path, Some("correct horse")).unwrap();
    assert_eq!(back.mode(), Mode::Password);
    let master = back.master().unwrap().clone();
    assert!(master.matches("correct horse"));
    assert!(!master.matches("nope"));
    assert_eq!(back.list(), store.list());

    // Back to DPAPI: opens without a password again.
    back.set_mode(None);
    back.save().unwrap();
    assert_eq!(Store::open(&path, None).unwrap().list(), store.list());
}

#[test]
fn master_password_has_a_minimum_length() {
    let short = "x".repeat(MASTER_PASSWORD_MIN - 1);
    assert_eq!(MasterKey::derive("").err().unwrap().code, "password_too_short");
    assert_eq!(MasterKey::derive(&short).err().unwrap().code, "password_too_short");
    assert!(MasterKey::derive(&"x".repeat(MASTER_PASSWORD_MIN)).is_ok());
}

#[test]
fn corrupt_file_is_an_error_and_left_untouched() {
    let tmp = Tmp::new("corrupt");
    let path = tmp.store();
    fs::write(&path, b"RAMNEXT\0\x01\x00garbage that is not dpapi").unwrap();
    assert_eq!(Store::open(&path, None).unwrap_err().code, "store_corrupt");
    fs::write(&path, b"not even our magic").unwrap();
    assert_eq!(Store::open(&path, None).unwrap_err().code, "store_corrupt");
    assert_eq!(fs::read(&path).unwrap(), b"not even our magic");
}

#[test]
fn absurd_kdf_cost_in_header_is_corrupt() {
    let tmp = Tmp::new("kdfcap");
    let path = tmp.store();
    let mut store = Store::open(&path, None).unwrap();
    store.set_mode(Some(MasterKey::derive("correct horse").unwrap()));
    store.save().unwrap();
    let mut bytes = fs::read(&path).unwrap();
    bytes[26..30].copy_from_slice(&u32::MAX.to_le_bytes()); // m_kib
    fs::write(&path, &bytes).unwrap();
    assert_eq!(
        Store::open(&path, Some("correct horse")).unwrap_err().code,
        "store_corrupt"
    );
}

#[test]
fn backup_keeps_last_good_and_rotates_after_8h() {
    let tmp = Tmp::new("backup");
    let path = tmp.store();
    let mut store = Store::open(&path, None).unwrap();
    store.upsert(account(1, "one"));
    store.save().unwrap();
    assert!(!bak(&path).exists(), "first save has nothing to back up");

    let first = fs::read(&path).unwrap();
    store.upsert(account(2, "two"));
    store.save().unwrap();
    assert_eq!(
        fs::read(bak(&path)).unwrap(),
        first,
        "backup holds the previous good file"
    );

    // A young backup is kept.
    store.upsert(account(3, "three"));
    store.save().unwrap();
    assert_eq!(fs::read(bak(&path)).unwrap(), first);

    // Older than 8 h: replaced with the current file.
    let before = fs::read(&path).unwrap();
    let old = SystemTime::now() - Duration::from_secs(9 * 3600);
    fs::File::options()
        .write(true)
        .open(bak(&path))
        .unwrap()
        .set_modified(old)
        .unwrap();
    store.upsert(account(4, "four"));
    store.save().unwrap();
    assert_eq!(fs::read(bak(&path)).unwrap(), before);
    assert_eq!(Store::open(bak(&path), None).unwrap().list().len(), 3);
}

#[test]
fn upsert_remove_reorder_set_group() {
    let tmp = Tmp::new("ops");
    let path = tmp.store();
    let mut store = Store::open(&path, None).unwrap();
    for (id, n) in [(1, "a"), (2, "b"), (3, "c")] {
        store.upsert(account(id, n));
    }
    let ids = |s: &Store| s.list().iter().map(|a| a.user_id).collect::<Vec<_>>();
    assert_eq!(ids(&store), [1, 2, 3]);

    // Upsert of an existing id keeps its place.
    let mut b = account(2, "b2");
    b.alias = "renamed".into();
    store.upsert(b);
    assert_eq!(ids(&store), [1, 2, 3]);
    assert_eq!(store.get(2).unwrap().alias, "renamed");

    store.reorder(&[3, 1]);
    assert_eq!(ids(&store), [3, 1, 2]);
    assert_eq!(store.list().iter().map(|a| a.order).collect::<Vec<_>>(), [0, 1, 2]);

    store.set_group(&[1, 2], "2 Farm");
    assert_eq!(store.get(1).unwrap().group, "2 Farm");
    assert_eq!(store.get(3).unwrap().group, "Default");

    assert_eq!(store.remove(1).unwrap().user_id, 1);
    assert!(store.remove(1).is_none());
    assert_eq!(ids(&store), [3, 2]);

    store.save().unwrap();
    assert_eq!(ids(&Store::open(&path, None).unwrap()), [3, 2]);
}

#[test]
fn secrets_never_show_in_debug() {
    let a = account(9, "nine");
    assert!(!format!("{a:?}").contains("FAKE_COOKIE"));
}
