//! `ram_core::procs` controls on a process this test starts (`examples/dummy_client.rs`), never on Roblox: the scanner
//! and every control are pointed at the dummy's exe name and pid.

use std::{
    collections::HashMap,
    path::PathBuf,
    process::{Child, Command},
    time::{Duration, Instant},
};

use ram_core::{
    launch::btid::new_btid,
    procs::{
        control::{self, Control, Priority, WindowCmd},
        scan::{ClientInfo, ClientState, Scanner},
    },
};

const EXE: &str = "dummy_client.exe";

/// Kills the dummy when the test ends, pass or fail.
struct Dummy(Child);

impl Drop for Dummy {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn dummy_path() -> PathBuf {
    // `cargo test` builds examples into `target/<profile>/examples`; the test exe lives somewhere below that profile dir.
    let exe = std::env::current_exe().unwrap();
    exe.ancestors()
        .map(|d| d.join("examples").join(EXE))
        .find(|p| p.is_file())
        .expect("dummy_client example is built by cargo test")
}

fn find(scanner: &mut Scanner, by: &HashMap<String, u64>, pid: u32) -> Option<ClientInfo> {
    scanner.scan(by).into_iter().find(|c| c.pid == pid)
}

/// Polls until the dummy's row satisfies `ok` (window calls are asynchronous).
fn wait_for(
    scanner: &mut Scanner,
    by: &HashMap<String, u64>,
    pid: u32,
    ok: impl Fn(&ClientInfo) -> bool,
) -> ClientInfo {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(c) = find(scanner, by, pid).filter(|c| ok(c)) {
            return c;
        }
        assert!(Instant::now() < end, "timed out waiting on the dummy client");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn controls_act_on_the_test_child_only() {
    let btid = new_btid();
    let child = Dummy(
        Command::new(dummy_path())
            .args(["--app", "-t", "TICKET", "-j", "JOIN", "-b", &btid])
            .spawn()
            .expect("dummy_client example is built by cargo test"),
    );
    let pid = child.0.id();
    let by = HashMap::from([(btid.clone(), 7u64)]);
    let mut sc = Scanner::new(EXE).unwrap();

    // Mapped to its account by `-b`, with its window.
    let row = wait_for(&mut sc, &by, pid, |c| c.state == ClientState::Running);
    assert_eq!(row.account_id, Some(7));
    assert_eq!(row.btid.as_deref(), Some(btid.as_str()));
    assert_eq!(row.title, "Roblox");
    assert!(row.ram_bytes > 0 && row.started_at > 0);

    control::apply(
        pid,
        EXE,
        Control::Priority {
            priority: Priority::BelowNormal,
        },
    )
    .unwrap();
    assert_eq!(control::priority(pid).unwrap(), Some(Priority::BelowNormal));
    control::apply(
        pid,
        EXE,
        Control::Priority {
            priority: Priority::Normal,
        },
    )
    .unwrap();
    assert_eq!(control::priority(pid).unwrap(), Some(Priority::Normal));

    let (_, all) = control::affinity(pid).unwrap();
    let first_cpu = all.isolate_lowest_one();
    control::apply(pid, EXE, Control::Affinity { mask: first_cpu }).unwrap();
    assert_eq!(control::affinity(pid).unwrap().0, first_cpu);
    let none = control::apply(pid, EXE, Control::Affinity { mask: 0 }).unwrap_err();
    assert_eq!(none.code, "affinity_invalid");

    let before = find(&mut sc, &by, pid).unwrap().ram_bytes;
    control::apply(pid, EXE, Control::Trim).unwrap();
    let after = find(&mut sc, &by, pid).unwrap().ram_bytes;
    assert!(after < before, "trim shrinks the working set ({before} -> {after})");

    control::apply(
        pid,
        EXE,
        Control::Window {
            cmd: WindowCmd::Minimize,
        },
    )
    .unwrap();
    wait_for(&mut sc, &by, pid, |c| c.state == ClientState::Minimized);
    control::apply(pid, EXE, Control::Window { cmd: WindowCmd::Hide }).unwrap();
    wait_for(&mut sc, &by, pid, |c| c.state == ClientState::Hidden);
    control::apply(pid, EXE, Control::Window { cmd: WindowCmd::Show }).unwrap();
    wait_for(&mut sc, &by, pid, |c| c.state == ClientState::Running);

    // The pid re-check: the same pid under another exe name is refused (that is how a reused pid looks).
    let other = control::apply(pid, "RobloxPlayerBeta.exe", Control::Trim).unwrap_err();
    assert_eq!(other.code, "process_gone");

    control::apply(pid, EXE, Control::Close).unwrap();
    let mut child = child;
    let status = child.0.wait().unwrap();
    assert!(
        !status.success(),
        "the dummy ignores WM_CLOSE, so close ended in a kill"
    );
    assert_eq!(
        control::apply(pid, EXE, Control::Trim).unwrap_err().code,
        "process_gone"
    );
}
