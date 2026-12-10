//! Roblox web client. Every call takes the cookie explicitly; nothing is global.

mod api;
mod client;
pub mod cookie;

pub use api::{QuickLoginInfo, User};
pub use client::{Client, RobloxError, Urls, install_crypto};
pub(crate) use client::{network, retry_after};
