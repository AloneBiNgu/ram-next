//! Multi Roblox (upstream `UpdateMultiRoblox`): while this app owns the named mutex `ROBLOX_singletonMutex`, a new
//! Roblox client does not close the running one. Off by default: Roblox may treat it as a client modification.

use std::{
    sync::mpsc,
    thread::{self, JoinHandle},
};

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, WAIT_ABANDONED, WAIT_OBJECT_0},
        System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject},
    },
    core::HSTRING,
};

use crate::{AppError, AppResult};

pub const ROBLOX_MUTEX: &str = "ROBLOX_singletonMutex";

/// Owns a named mutex until dropped. Ownership belongs to a thread, so a dedicated thread holds it.
pub struct Hold {
    stop: Option<mpsc::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Hold {
    /// Errors: `multi_instance_busy` when another process owns the mutex (a Roblox client already running).
    pub fn acquire(name: &str) -> AppResult<Self> {
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let name = HSTRING::from(name);
        let thread = thread::spawn(move || {
            // SAFETY: Win32 calls on a handle created, owned and closed by this thread only.
            unsafe {
                let h = match CreateMutexW(None, true, &name) {
                    Ok(h) => h,
                    Err(e) => return drop(ready_tx.send(Err(e.message()))),
                };
                // An existing mutex ignores the initial-owner flag: take it only if nobody holds it.
                let owned = GetLastError() != ERROR_ALREADY_EXISTS
                    || matches!(WaitForSingleObject(h, 0), WAIT_OBJECT_0 | WAIT_ABANDONED);
                if !owned {
                    let _ = CloseHandle(h);
                    return drop(ready_tx.send(Err("held by another process".into())));
                }
                let _ = ready_tx.send(Ok(()));
                let _ = stop_rx.recv(); // returns when `Hold` drops the sender
                let _ = ReleaseMutex(h);
                let _ = CloseHandle(h);
            }
        });
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                stop: Some(stop_tx),
                thread: Some(thread),
            }),
            Ok(Err(m)) => {
                let _ = thread.join();
                Err(AppError::new("multi_instance_busy", m))
            }
            Err(_) => Err(AppError::new("multi_instance_busy", "mutex thread failed")),
        }
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_owner_at_a_time_and_released_on_drop() {
        // Never the real Roblox name: tests must not touch a running client.
        let name = format!("ram-core-test-mutex-{}", std::process::id());
        let a = Hold::acquire(&name).unwrap();
        assert_eq!(Hold::acquire(&name).err().unwrap().code, "multi_instance_busy");
        drop(a);
        let _b = Hold::acquire(&name).unwrap();
    }
}
