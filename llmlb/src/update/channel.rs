//! 更新チャンネル（Issue #1044）
#![allow(missing_docs, dead_code)]

use super::github::GitHubRelease;
use super::UpdateManager;
use crate::common::error::LbError;
use semver::Version;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

/// `settings` テーブル上のキー
pub const KEY_UPDATE_CHANNEL: &str = "update_channel";

/// 更新の候補にする版の範囲
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateChannel {
    /// 正式版だけ
    #[default]
    Stable,
    /// 正式版とRC版
    ReleaseCandidates,
}

pub async fn load_channel(_pool: &SqlitePool) -> UpdateChannel {
    UpdateChannel::Stable
}

pub(crate) fn version_label(version: &str) -> String {
    version.to_string()
}

pub(super) fn select_release(
    _channel: UpdateChannel,
    _current: &Version,
    _releases: Vec<GitHubRelease>,
    _applicable: impl Fn(&GitHubRelease) -> bool,
) -> Option<(Version, GitHubRelease)> {
    None
}

impl UpdateManager {
    pub fn channel(&self) -> UpdateChannel {
        UpdateChannel::Stable
    }
    pub fn restore_channel(&self, _channel: UpdateChannel) {}
    pub async fn check_after_switch(&self) {}
    pub async fn switch_channel(
        &self,
        _pool: &SqlitePool,
        _actor: &str,
        _channel: UpdateChannel,
    ) -> Result<(), LbError> {
        Err(LbError::Internal("not implemented".into()))
    }
}
