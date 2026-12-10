//! Launching Roblox as an account: auth ticket, `roblox-player:` URI, join targets, client settings.

pub mod btid;
pub mod client_settings;
pub mod games;
pub mod multi;
pub mod procs;
mod servers;
mod ticket;
pub mod uri;
pub mod vip;

use crate::{AppError, roblox::RobloxError};

/// Where to join. Built by [`vip::resolve`] from what the user typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Normal {
        place: u64,
    },
    Job {
        place: u64,
        job: String,
    },
    Private {
        place: u64,
        access_code: Option<String>,
        link_code: Option<String>,
    },
    Follow {
        user_id: u64,
    },
}

impl Target {
    /// The place to record in recent games (follow joins have none until the client is in).
    pub fn place(&self) -> Option<u64> {
        match self {
            Self::Normal { place } | Self::Job { place, .. } | Self::Private { place, .. } => Some(*place),
            Self::Follow { .. } => None,
        }
    }
}

/// Launch failures; none carries a cookie or ticket.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LaunchError {
    #[error(transparent)]
    Roblox(#[from] RobloxError),
    #[error("Roblox returned no launch ticket")]
    NoTicket,
    #[error("not understood: {0}")]
    BadTarget(String),
    #[error("the private server link is invalid or expired")]
    LinkInvalid,
    #[error("no Roblox user named {0}")]
    UserNotFound(String),
    #[error("no public server with a free slot")]
    NoServers,
}

impl From<LaunchError> for AppError {
    fn from(e: LaunchError) -> Self {
        let code = match &e {
            LaunchError::Roblox(r) => return r.clone().into(),
            LaunchError::NoTicket => "launch_no_ticket",
            LaunchError::BadTarget(_) => "target_invalid",
            LaunchError::LinkInvalid => "link_invalid",
            LaunchError::UserNotFound(_) => "user_not_found",
            LaunchError::NoServers => "no_servers",
        };
        AppError::new(code, e.to_string())
    }
}
