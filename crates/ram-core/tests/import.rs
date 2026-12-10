use std::{fs, path::PathBuf};

use chrono::{TimeZone, Utc};
use ram_core::{
    account::{Account, Secret},
    crypto, import,
    store::Store,
};

fn fixture(name: &str) -> Vec<u8> {
    fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
}

fn assert_fixture_accounts(accounts: &[Account]) {
    assert_eq!(accounts.len(), 3);
    let a = &accounts[0];
    assert_eq!(a.user_id, 1001);
    assert_eq!(a.username, "alpha_one");
    assert!(a.cookie.expose().ends_with("_FAKE_COOKIE_ALPHA"));
    assert_eq!(a.alias, "Alpha");
    assert_eq!(a.description, "main alt");
    assert_eq!(a.group, "1 Main");
    assert_eq!(a.fields.get("SavedPlaceId").map(String::as_str), Some("5315046213"));
    assert_eq!(a.password.as_ref().map(Secret::expose), Some("fake-pass-1"));
    assert_eq!(a.browser_tracker_id.as_deref(), Some("123456789012"));
    assert!(a.valid);
    // 10:15:30.1234567+07:00 → 03:15:30.1234567 UTC
    assert_eq!(
        a.last_use,
        Some(Utc.with_ymd_and_hms(2024, 3, 1, 3, 15, 30).unwrap() + chrono::Duration::nanoseconds(123_456_700))
    );
    assert_eq!(a.last_attempted_refresh, None, "DateTime.MinValue means never");

    let b = &accounts[1];
    assert_eq!(b.group, "Default", "missing Group defaults");
    assert_eq!(b.alias, "");
    assert_eq!(b.password, None);
    assert_eq!(b.browser_tracker_id, None);
    assert!(!b.valid);
    assert!(b.last_use.is_some(), "offset-less dates are read as local time");

    let c = &accounts[2];
    assert_eq!(c.last_use, None);
    assert_eq!(c.browser_tracker_id, None, "empty tracker id is no tracker id");
    assert_eq!(c.password, None, "empty password is no password");
    assert_eq!(c.group, "Farm");
}

#[test]
fn plain_json() {
    assert_fixture_accounts(&import::decode(&fixture("AccountData.plain.json"), None).unwrap());
}

#[test]
fn plain_json_with_bom() {
    let mut bytes = b"\xEF\xBB\xBF".to_vec();
    bytes.extend(fixture("AccountData.plain.json"));
    assert_fixture_accounts(&import::decode(&bytes, None).unwrap());
}

#[test]
fn dpapi_with_upstream_entropy() {
    let protected = crypto::dpapi_protect(&fixture("AccountData.plain.json"), import::DPAPI_ENTROPY).unwrap();
    assert_fixture_accounts(&import::decode(&protected, None).unwrap());
}

#[test]
fn upstream_entropy_matches_account_manager_hex() {
    // AccountManager.cs:93 `Entropy` bytes.
    let hex = "524f424c4f58204143434f554e54204d414e41474552207c203a29207c2042524f5547485420544f20594f55204255592069633377306c66";
    let expected: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    assert_eq!(import::DPAPI_ENTROPY, expected.as_slice());
    assert_eq!(import::RAM_HEADER.len(), 64);
}

#[test]
fn password_file_made_by_libsodium() {
    let bytes = fixture("AccountData.password.bin");
    assert!(import::is_password_protected(&bytes));
    assert_eq!(import::decode(&bytes, None).unwrap_err().code, "import_needs_password");
    assert_eq!(
        import::decode(&bytes, Some("wrong")).unwrap_err().code,
        "import_wrong_password"
    );
    assert_fixture_accounts(&import::decode(&bytes, Some("hunter22")).unwrap());
}

#[test]
fn garbage_is_unreadable() {
    assert_eq!(
        import::decode(b"\x00\x01 not json", None).unwrap_err().code,
        "import_unreadable"
    );
}

#[test]
fn merge_keeps_newer_last_use() {
    let dir = std::env::temp_dir().join(format!("ram-core-merge-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let mut store = Store::open(dir.join("accounts.dat"), None).unwrap();

    let mut local_newer = Account::new(1001, "alpha_local", Secret::new("LOCAL"));
    local_newer.last_use = Some(Utc.with_ymd_and_hms(2025, 1, 1, 0, 0, 0).unwrap());
    let mut local_older = Account::new(1002, "bravo_local", Secret::new("LOCAL"));
    local_older.last_use = None;
    store.upsert(local_older);
    store.upsert(local_newer);

    let incoming = import::decode(&fixture("AccountData.plain.json"), None).unwrap();
    let report = import::merge(&mut store, incoming);
    assert_eq!((report.added, report.updated, report.skipped), (1, 1, 1));
    assert_eq!(store.get(1001).unwrap().username, "alpha_local", "local is newer: kept");
    assert_eq!(
        store.get(1002).unwrap().username,
        "bravo_two",
        "incoming is newer: replaced"
    );
    assert_eq!(store.get(1002).unwrap().order, 0, "replaced account keeps its place");
    assert_eq!(store.get(1003).unwrap().username, "charlie_three");
}
