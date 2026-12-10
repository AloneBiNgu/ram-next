//! Long runs (server scans, bulk checks, unblock-everyone): one at a time, cancellable, waiting out 429s.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use crate::{AppError, AppResult, roblox::RobloxError};

/// Thrown by runs when the user pressed cancel.
pub fn cancelled() -> AppError {
    AppError::new("cancelled", "cancelled")
}

/// Sleeps `d`, returning early with `cancelled` when `cancel` is set.
pub(crate) async fn nap(d: Duration, cancel: &AtomicBool) -> AppResult<()> {
    let tick = Duration::from_millis(200);
    let mut left = d;
    while !left.is_zero() {
        if cancel.load(Ordering::SeqCst) {
            return Err(cancelled());
        }
        let step = left.min(tick);
        tokio::time::sleep(step).await;
        left -= step;
    }
    Ok(())
}

/// How many 429s one run waits out, and the longest single wait.
pub(crate) struct Patience {
    pub waits: u32,
    pub max: u32,
    pub cap_s: u64,
}

impl Patience {
    pub const fn new(max: u32, cap_s: u64) -> Self {
        Self { waits: 0, max, cap_s }
    }
}

/// Runs `f`, waiting out 429s (`retry-after`, capped; 5 s when Roblox names none) while the run has waits left.
/// The outer `Err` is only for cancel; the inner result is the call's last answer.
pub(crate) async fn patient<T, Fut>(
    p: &mut Patience,
    cancel: &AtomicBool,
    mut f: impl FnMut() -> Fut,
) -> AppResult<Result<T, RobloxError>>
where
    Fut: Future<Output = Result<T, RobloxError>>,
{
    loop {
        match f().await {
            Err(RobloxError::RateLimited { retry_after }) if p.waits < p.max => {
                p.waits += 1;
                let s = retry_after.unwrap_or(5).min(p.cap_s);
                nap(Duration::from_secs(s), cancel).await?;
            }
            r => return Ok(r),
        }
    }
}

/// One run at a time per owner (`busy`), with its cancel flag.
#[derive(Default)]
pub struct OneRun {
    busy: AtomicBool,
    pub cancel: AtomicBool,
}

/// Held while a run goes; dropping it frees the slot.
pub struct RunGuard<'a>(&'a OneRun);

impl OneRun {
    /// Starts a run, or fails with `code` when one is already going. Clears an old cancel.
    pub fn begin(&self, code: &str, message: &str) -> AppResult<RunGuard<'_>> {
        if self.busy.swap(true, Ordering::SeqCst) {
            return Err(AppError::new(code, message));
        }
        self.cancel.store(false, Ordering::SeqCst);
        Ok(RunGuard(self))
    }

    /// Asks the running run to stop before its next call.
    pub fn stop(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
}

impl Drop for RunGuard<'_> {
    fn drop(&mut self) {
        self.0.busy.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_run_at_a_time() {
        let r = OneRun::default();
        r.stop();
        let g = r.begin("busy", "x").unwrap();
        assert!(!r.cancel.load(Ordering::SeqCst), "a new run clears an old cancel");
        assert_eq!(r.begin("busy", "x").err().unwrap().code, "busy");
        drop(g);
        assert!(r.begin("busy", "x").is_ok());
    }
}
