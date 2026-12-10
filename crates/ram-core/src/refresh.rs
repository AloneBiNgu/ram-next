//! Automatic cookie refresh (upstream `AccountManager.cs` ~L797): accounts unused for a while get a fresh
//! `.ROBLOSECURITY` by signing out their other sessions, so a stale cookie does not expire unnoticed.

use chrono::{DateTime, TimeDelta, Utc};

use crate::{AppError, AppResult, account::Account, account::Secret, roblox::Client};

/// Field that opts an account out (upstream `GetField("NoCookieRefresh") != "true"`).
pub const OPT_OUT_FIELD: &str = "NoCookieRefresh";
/// Refresh when the account was last used more than this long ago (upstream `TotalDays > 20`).
const UNUSED: TimeDelta = TimeDelta::days(20);
/// And the last attempt is at least this old (upstream `TotalDays >= 7`).
const RETRY: TimeDelta = TimeDelta::days(7);

/// Upstream's rule. A missing date counts as long ago (upstream's `DateTime.MinValue`).
pub fn due_for_refresh(a: &Account, now: DateTime<Utc>) -> bool {
    a.fields.get(OPT_OUT_FIELD).map(String::as_str) != Some("true")
        && a.last_use.is_none_or(|t| now - t > UNUSED)
        && a.last_attempted_refresh.is_none_or(|t| now - t >= RETRY)
}

/// A new cookie for `cookie`: signs out every other session and takes the one Roblox sets
/// (upstream `LogOutOfOtherSessions(true)`).
pub async fn refresh_cookie(client: &Client, cookie: &str) -> AppResult<Secret> {
    client
        .sign_out_other_sessions(cookie)
        .await?
        .ok_or_else(|| AppError::new("no_new_cookie", "Roblox did not send a new cookie"))
}

/// Refreshes `a` in place: `last_attempted_refresh = now` on every attempt (upstream sets it before calling), the new
/// cookie on success. The caller writes both back to the store.
pub async fn refresh_account(client: &Client, a: &mut Account, now: DateTime<Utc>) -> AppResult<()> {
    a.last_attempted_refresh = Some(now);
    a.cookie = refresh_cookie(client, a.cookie.expose()).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(days_unused: i64, days_since_try: Option<i64>, now: DateTime<Utc>) -> Account {
        let mut a = Account::new(1, "alt", Secret::new("c"));
        a.last_use = Some(now - TimeDelta::days(days_unused));
        a.last_attempted_refresh = days_since_try.map(|d| now - TimeDelta::days(d));
        a
    }

    #[test]
    fn unused_boundary_is_more_than_20_days() {
        let now = Utc::now();
        assert!(!due_for_refresh(&at(19, None, now), now));
        assert!(!due_for_refresh(&at(20, None, now), now), "exactly 20 days is not > 20");
        assert!(due_for_refresh(&at(21, None, now), now));
    }

    #[test]
    fn retry_boundary_is_at_least_7_days() {
        let now = Utc::now();
        assert!(!due_for_refresh(&at(30, Some(6), now), now));
        assert!(due_for_refresh(&at(30, Some(7), now), now));
        assert!(due_for_refresh(&at(30, Some(8), now), now));
    }

    #[test]
    fn opt_out_field_and_missing_dates() {
        let now = Utc::now();
        let mut a = at(30, None, now);
        a.fields.insert(OPT_OUT_FIELD.into(), "true".into());
        assert!(!due_for_refresh(&a, now));
        a.fields.insert(OPT_OUT_FIELD.into(), "false".into());
        assert!(due_for_refresh(&a, now));
        let never = Account::new(2, "new", Secret::new("c"));
        assert!(due_for_refresh(&never, now), "never used = DateTime.MinValue upstream");
    }
}
