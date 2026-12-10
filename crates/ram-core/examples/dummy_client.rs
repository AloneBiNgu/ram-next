//! A stand-in for a Roblox client, for tests and the Processes smoke run only: a top-level window titled "Roblox"
//! that runs until killed. Arguments are ignored, so a command line like a client's (`--app -t T -j J -b <id>`)
//! can be passed for account mapping. `--busy` keeps one core about 30 % busy and holds 64 MB, so CPU and RAM move.

use std::time::{Duration, Instant};

use windows::{
    Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DispatchMessageW, GetMessageW, MSG, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    },
    core::w,
};

fn main() {
    if std::env::args().any(|a| a == "--busy") {
        std::thread::spawn(|| {
            let mut held = vec![1u8; 64 << 20];
            loop {
                let t = Instant::now();
                while t.elapsed() < Duration::from_millis(30) {
                    let i = t.elapsed().subsec_nanos() as usize % held.len();
                    held[i] ^= 1;
                }
                std::thread::sleep(Duration::from_millis(70));
            }
        });
    }
    // SAFETY: a plain window of the system "STATIC" class and a standard message loop on this thread.
    unsafe {
        let _ = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!("Roblox"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            120,
            120,
            420,
            300,
            None,
            None,
            None,
            None,
        );
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
        // The window was closed: stay alive like a client that ignores WM_CLOSE, until killed.
        loop {
            std::thread::sleep(Duration::from_secs(60));
        }
    }
}
