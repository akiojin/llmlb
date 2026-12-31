//! Self-update manager.
//!
//! This module implements:
//! - Update discovery via GitHub Releases
//! - Background download of the preferred payload for the current platform
//! - User-approved apply flow: drain inference requests, then restart into the new version
//! - Internal helper modes (`__internal`) to safely replace binaries / run installers
//! - Update scheduling (immediate / idle / time-based)
//! - Update history recording

mod apply;
mod cache;
mod channel;
mod check;
mod download;
mod dto;
#[cfg(any(windows, test))]
mod file_replace;
mod github;
mod helper;
#[cfg(any(windows, test))]
mod helper_log;
pub mod history;
#[cfg(any(windows, test))]
mod installer_preflight;
#[cfg(target_os = "macos")]
mod macos_installer;
mod manager;
#[cfg(any(target_os = "windows", target_os = "macos"))]
mod notifier;
mod payload;
mod platform;
pub mod schedule;
#[cfg(any(target_os = "windows", target_os = "macos"))]
mod tray;
#[cfg(any(windows, test))]
mod windows_installer;

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(crate) use channel::{candidate_confirmation, version_label};
pub use channel::{load_channel, UpdateChannel, KEY_UPDATE_CHANNEL};
pub use dto::*;
pub(crate) use helper::{internal_apply_update, internal_rollback, internal_run_installer};
pub use manager::UpdateManager;
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub use notifier::UpdateNotifier;
#[cfg(windows)]
pub(crate) use windows_installer::run_windows_installer_worker;

#[cfg(test)]
mod tests;
