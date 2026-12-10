use std::{collections::BTreeMap, fmt};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

pub const ALIAS_MAX: usize = 50;
pub const DESCRIPTION_MAX: usize = 5000;
pub const DEFAULT_GROUP: &str = "Default";

/// A string that never shows in `Debug` output and is wiped from memory on drop.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl Secret {
    pub fn new(s: impl Into<String>) -> Self {
        Self(s.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(***)")
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

fn default_group() -> String {
    DEFAULT_GROUP.into()
}

/// One Roblox account; `user_id` is its id everywhere.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub user_id: u64,
    pub username: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub alias: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_group")]
    pub group: String,
    pub cookie: Secret,
    #[serde(default)]
    pub password: Option<Secret>,
    #[serde(default)]
    pub fields: BTreeMap<String, String>,
    #[serde(default)]
    pub last_use: Option<DateTime<Utc>>,
    #[serde(default)]
    pub last_attempted_refresh: Option<DateTime<Utc>>,
    #[serde(default)]
    pub browser_tracker_id: Option<String>,
    #[serde(default)]
    pub valid: bool,
    /// Last balance read from Roblox; `None` until the first refresh.
    #[serde(default)]
    pub robux: Option<i64>,
    #[serde(default)]
    pub order: u32,
}

impl Account {
    pub fn new(user_id: u64, username: impl Into<String>, cookie: Secret) -> Self {
        Self {
            user_id,
            username: username.into(),
            display_name: None,
            alias: String::new(),
            description: String::new(),
            group: default_group(),
            cookie,
            password: None,
            fields: BTreeMap::new(),
            last_use: None,
            last_attempted_refresh: None,
            browser_tracker_id: None,
            valid: true,
            robux: None,
            order: 0,
        }
    }
}

/// Upstream group naming: a leading `\d{1,3}\s?` sets the group's rank and is hidden from its title.
/// Returns `(rank, title)`; unnumbered groups rank after numbered ones.
pub fn group_rank(group: &str) -> (u32, &str) {
    let digits = group.bytes().take(3).take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return (u32::MAX, group);
    }
    let rest = &group[digits..];
    let title = rest.strip_prefix(|c: char| c.is_whitespace()).unwrap_or(rest);
    (group[..digits].parse().unwrap_or(u32::MAX), title)
}

#[cfg(test)]
mod tests {
    use super::group_rank;

    #[test]
    fn group_rank_strips_numeric_prefix() {
        assert_eq!(group_rank("1 Main"), (1, "Main"));
        assert_eq!(group_rank("02Farm"), (2, "Farm"));
        assert_eq!(group_rank("999 Last"), (999, "Last"));
        assert_eq!(group_rank("1234 X"), (123, "4 X"));
        assert_eq!(group_rank("Default"), (u32::MAX, "Default"));
        assert_eq!(group_rank(""), (u32::MAX, ""));
    }
}
