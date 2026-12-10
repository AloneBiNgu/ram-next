//! RAM Next core: everything that does not need a window.

pub mod account;
pub mod bulk;
pub mod crypto;
pub mod error;
pub mod finder;
pub mod fsutil;
pub mod import;
pub mod launch;
pub mod net;
pub mod nexus;
pub mod outfits;
pub mod paths;
pub mod presence;
pub mod procs;
pub mod refresh;
pub mod roblox;
pub mod run;
pub mod servers;
pub mod settings;
pub mod store;
pub mod utils;
pub mod webapi;

pub use error::{AppError, AppResult};
