//! BrowserTrackerID: the id Roblox puts on the client's command line, so a client can be traced to its account.

use crate::crypto::random;

fn between(lo: u32, hi: u32) -> u32 {
    lo + u32::from_le_bytes(random::<4>()) % (hi - lo)
}

/// Upstream `Account.JoinServer`: `rand(100000,175000)` then `rand(100000,900000)`, 12 digits.
pub fn new_btid() -> String {
    format!("{}{}", between(100_000, 175_000), between(100_000, 900_000))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twelve_digits_in_upstream_ranges() {
        for _ in 0..500 {
            let id = new_btid();
            assert_eq!(id.len(), 12, "{id}");
            let (a, b): (u32, u32) = (id[..6].parse().unwrap(), id[6..].parse().unwrap());
            assert!(
                (100_000..175_000).contains(&a) && (100_000..900_000).contains(&b),
                "{id}"
            );
        }
        assert_ne!(new_btid(), new_btid());
    }
}
