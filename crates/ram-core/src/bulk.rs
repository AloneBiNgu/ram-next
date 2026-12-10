//! Bulk checks over many accounts: cookie validity, Robux, limiteds (collectibles count and RAP). Read-only.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use reqwest::Method;
use serde::{Deserialize, Serialize};

use crate::{
    AppError, AppResult,
    account::Secret,
    roblox::{Client, RobloxError},
    servers::nap,
};

/// 429s one run waits out before a check gives up, and the longest single wait.
const RATE_WAITS: u32 = 8;
const RATE_WAIT_CAP_S: u64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Check {
    Cookie,
    Robux,
    Limiteds,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CheckValue {
    Cookie { valid: bool },
    Robux { robux: i64 },
    Limiteds { count: u32, rap: i64 },
}

/// One check of one account: a value or an error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    pub account_id: u64,
    pub check: Check,
    pub value: Option<CheckValue>,
    pub error: Option<AppError>,
}

/// An account to check (its user id and cookie).
pub struct Target {
    pub id: u64,
    pub cookie: Secret,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkReport {
    pub results: Vec<CheckResult>,
    /// The run stopped early; `results` holds what was checked before.
    pub cancelled: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Collectible {
    #[serde(default)]
    recent_average_price: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CollectiblePage {
    data: Vec<Collectible>,
    next_page_cursor: Option<String>,
}

/// Runs `f`, waiting out 429s (`retry-after`, capped) while the run has waits left. `Err` only for cancel.
async fn patient<T, Fut>(waits: &mut u32, cancel: &AtomicBool, f: impl Fn() -> Fut) -> AppResult<Result<T, RobloxError>>
where
    Fut: Future<Output = Result<T, RobloxError>>,
{
    loop {
        match f().await {
            Err(RobloxError::RateLimited { retry_after }) if *waits < RATE_WAITS => {
                *waits += 1;
                let s = retry_after.unwrap_or(5).min(RATE_WAIT_CAP_S);
                nap(Duration::from_secs(s), cancel).await?;
            }
            r => return Ok(r),
        }
    }
}

impl Client {
    /// Limiteds the user owns and their summed recent average price (RAP), all pages of 100.
    /// Docs: inventory v1 `GET /v1/users/{userId}/assets/collectibles?limit&cursor&sortOrder` →
    /// `{nextPageCursor, data: [{userAssetId, assetId, name, recentAveragePrice, …}]}` (checked live 2026-12-11).
    /// Inventory privacy applies since 2026-01 (devforum 62889/109); the account's own cookie may read its own.
    pub async fn collectibles(&self, cookie: &str, user_id: u64) -> Result<(u32, i64), RobloxError> {
        let (mut count, mut rap, mut cursor) = (0u32, 0i64, String::new());
        loop {
            let url = format!(
                "{}/v1/users/{user_id}/assets/collectibles?limit=100&sortOrder=Asc&cursor={}",
                self.urls.inventory,
                crate::launch::uri::encode(&cursor)
            );
            let page: CollectiblePage = self.json(Some(cookie), Method::GET, &url, None).await?;
            count += page.data.len() as u32;
            rap += page.data.iter().filter_map(|c| c.recent_average_price).sum::<i64>();
            match page.next_page_cursor.filter(|c| !c.is_empty() && *c != cursor) {
                Some(c) => cursor = c,
                None => return Ok((count, rap)),
            }
        }
    }

    /// Runs `checks` for each target, one account at a time with `spacing` between accounts. 429s are waited out.
    /// An invalid cookie skips that account's other checks. `progress(done, total, results of that account)` follows
    /// each account; `cancel` stops before the next call and returns what was checked.
    pub async fn check_accounts(
        &self,
        targets: &[Target],
        checks: &[Check],
        spacing: Duration,
        cancel: &AtomicBool,
        mut progress: impl FnMut(u32, u32, &[CheckResult]),
    ) -> BulkReport {
        let mut report = BulkReport::default();
        let mut waits = 0;
        let total = targets.len() as u32;
        for (i, t) in targets.iter().enumerate() {
            if cancel.load(Ordering::SeqCst) || (i > 0 && nap(spacing, cancel).await.is_err()) {
                report.cancelled = true;
                break;
            }
            let start = report.results.len();
            let mut dead = false;
            for &check in checks {
                let c = t.cookie.expose();
                let outcome = if dead {
                    Ok(Err(RobloxError::CookieInvalid))
                } else {
                    match check {
                        Check::Cookie => patient(&mut waits, cancel, || self.authenticated_user(c))
                            .await
                            .map(|r| match r {
                                Ok(_) => Ok(CheckValue::Cookie { valid: true }),
                                Err(RobloxError::CookieInvalid) => Ok(CheckValue::Cookie { valid: false }),
                                Err(e) => Err(e),
                            }),
                        Check::Robux => patient(&mut waits, cancel, || self.robux(c))
                            .await
                            .map(|r| r.map(|robux| CheckValue::Robux { robux })),
                        Check::Limiteds => patient(&mut waits, cancel, || self.collectibles(c, t.id))
                            .await
                            .map(|r| r.map(|(count, rap)| CheckValue::Limiteds { count, rap })),
                    }
                };
                let Ok(outcome) = outcome else {
                    report.cancelled = true;
                    break;
                };
                dead |= matches!(
                    outcome,
                    Ok(CheckValue::Cookie { valid: false }) | Err(RobloxError::CookieInvalid)
                );
                let (value, error) = match outcome {
                    Ok(v) => (Some(v), None),
                    Err(e) => (None, Some(AppError::from(e))),
                };
                report.results.push(CheckResult {
                    account_id: t.id,
                    check,
                    value,
                    error,
                });
            }
            progress(i as u32 + 1, total, &report.results[start..]);
            if report.cancelled {
                break;
            }
        }
        report
    }
}
