//! 更新チャンネル（Issue #1044）
//!
//! 候補にする版の範囲を全体管理者が選ぶ。既定は正式版だけで、選んだ環境だけがRC版も候補に
//! する。候補はこの設定だけで決まり、ビルドの種類では変わらない。

use super::github::{parse_tag_to_version, GitHubRelease};
use super::schedule::UpdateSchedule;
#[cfg(any(target_os = "windows", target_os = "macos"))]
use super::tray::notify_tray_up_to_date;
use super::{PayloadState, UpdateManager, UpdateState};
use crate::common::error::LbError;
use crate::db::settings::SettingsStorage;
use semver::Version;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use std::fs;
use std::path::{Path, PathBuf};

/// `settings` テーブル上のキー
pub const KEY_UPDATE_CHANNEL: &str = "update_channel";

/// 更新の失敗を調べるための記録。版ごとのフォルダーに置く
pub(super) const HELPER_LOG_FILE: &str = "helper.log";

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

impl UpdateChannel {
    fn as_str(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::ReleaseCandidates => "release_candidates",
        }
    }

    pub(super) fn includes(self, version: &Version) -> bool {
        version.build.is_empty()
            && (version.pre.is_empty()
                || (self == Self::ReleaseCandidates && is_release_candidate(version)))
    }
}

/// 確認や取得を始めた時点のチャンネル。切り替えるたびに変わり、元に戻しても一致しない
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Selection {
    pub(super) channel: UpdateChannel,
    switches: u64,
}

fn is_release_candidate(version: &Version) -> bool {
    version
        .pre
        .strip_prefix("rc.")
        .is_some_and(|number| number.parse::<u64>().is_ok())
}

#[cfg(any(test, target_os = "windows", target_os = "macos"))]
/// 表示用の版数。RC版は、版数の `-rc.N` だけに頼らず明記する
pub(crate) fn version_label(version: &str) -> String {
    match Version::parse(version) {
        Ok(parsed) if is_release_candidate(&parsed) => {
            format!("v{version} (Release candidate)")
        }
        _ => format!("v{version}"),
    }
}

/// RC版の適用の前に尋ねる文。正式版は `None`
#[cfg(any(test, target_os = "windows", target_os = "macos"))]
pub(crate) fn candidate_confirmation(version: &str) -> Option<String> {
    let parsed = Version::parse(version).ok()?;
    is_release_candidate(&parsed).then(|| {
        format!(
            "Install release candidate v{version}?\n\n\
             Release candidates have not been fully tested. Rollback restores the program only, \
             not the database. The previous version does not start if the update changed the \
             database, so back up the database before updating."
        )
    })
}

/// 保存されているチャンネルを読む。未設定、読めない、知らない値はどれも正式版だけとする
pub async fn load_channel(pool: &SqlitePool) -> UpdateChannel {
    match SettingsStorage::new(pool.clone())
        .get_setting(KEY_UPDATE_CHANNEL)
        .await
    {
        Ok(Some(value)) if value == UpdateChannel::ReleaseCandidates.as_str() => {
            UpdateChannel::ReleaseCandidates
        }
        Ok(_) => UpdateChannel::Stable,
        Err(error) => {
            tracing::warn!("Failed to load the update channel, using stable: {error}");
            UpdateChannel::Stable
        }
    }
}

/// 現行版より新しく、チャンネルの範囲に入る版のうち、版数が最も新しいものを選ぶ
///
/// 版数として読めないタグと、`applicable` でない版は飛ばす。
pub(super) fn select_release(
    channel: UpdateChannel,
    current: &Version,
    releases: Vec<GitHubRelease>,
    applicable: impl Fn(&GitHubRelease) -> bool,
) -> Option<(Version, GitHubRelease)> {
    releases
        .into_iter()
        .filter_map(|release| Some((parse_tag_to_version(&release.tag_name).ok()?, release)))
        .filter(|(version, release)| {
            version > current && channel.includes(version) && applicable(release)
        })
        .max_by(|(a, _), (b, _)| a.cmp(b))
}

/// 記録があればそれだけを残し、なければフォルダーごと消す
fn remove_all_but_log(dir: &Path) -> std::io::Result<()> {
    if !dir.join(HELPER_LOG_FILE).try_exists()? {
        return fs::remove_dir_all(dir);
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_name() == HELPER_LOG_FILE {
            continue;
        }
        if entry.file_type()?.is_dir() {
            fs::remove_dir_all(entry.path())?;
        } else {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

pub(super) fn targets_release_candidate(schedule: &UpdateSchedule) -> bool {
    Version::parse(&schedule.target_version)
        .is_ok_and(|version| !UpdateChannel::Stable.includes(&version))
}

impl UpdateManager {
    /// 現在のチャンネル
    pub fn channel(&self) -> UpdateChannel {
        self.selection().channel
    }

    /// 確認や適用を始める前に控え、結果を記録するときに渡す
    pub fn selection(&self) -> Selection {
        *self.inner.selection.borrow()
    }

    /// 確認の結果の保存先
    ///
    /// 切戻した旧版は `update-check.json` をそのまま使い、RC版の確認も尋ねないため、RC版を含む
    /// 結果は別のファイルに置く。
    pub(super) fn cache_path(&self, channel: UpdateChannel) -> PathBuf {
        match channel {
            UpdateChannel::Stable => self.inner.cache_path.clone(),
            UpdateChannel::ReleaseCandidates => {
                self.inner.cache_path.with_file_name("update-check-rc.json")
            }
        }
    }

    /// 起動時に、保存されているチャンネルを反映する
    pub async fn restore_channel(&self, channel: UpdateChannel) {
        let state = self.inner.state.write().await;
        self.inner
            .selection
            .send_modify(|selection| selection.channel = channel);
        self.discard_excluded_downloads(&state);
    }

    /// チャンネルを切り替え、切替前の候補を破棄する
    ///
    /// 設定と監査を同時に保存できたときだけ切り替える。更新の進行中と、範囲から外れる版の
    /// 適用が予約されている間は [`LbError::Conflict`] を返す。切り替えたかどうかを返す。
    pub async fn switch_channel(
        &self,
        pool: &SqlitePool,
        actor: &str,
        channel: UpdateChannel,
    ) -> Result<bool, LbError> {
        // 確認の結果はこのロックの中で採用するため、保存と切替の間に割り込ませない
        let mut state = self.inner.state.write().await;
        let previous = self.channel();
        if previous == channel {
            return Ok(false);
        }
        if state.is_in_progress() {
            return Err(LbError::Conflict("An update is in progress".to_string()));
        }
        if channel == UpdateChannel::Stable {
            let schedule = self.get_schedule().map_err(|error| {
                LbError::Internal(format!("Failed to read the update schedule: {error:#}"))
            })?;
            if let Some(schedule) = schedule.filter(targets_release_candidate) {
                return Err(LbError::Conflict(format!(
                    "Cancel the scheduled update to v{} first",
                    schedule.target_version
                )));
            }
        }
        // 残すと、破棄した候補が後で使われる。消せないときは切り替えない
        for channel in [UpdateChannel::Stable, UpdateChannel::ReleaseCandidates] {
            if let Err(error) = fs::remove_file(self.cache_path(channel)) {
                if error.kind() != std::io::ErrorKind::NotFound {
                    return Err(LbError::Internal(format!(
                        "Failed to remove the previous update check: {error}"
                    )));
                }
            }
        }
        // 一部だけ削除された場合や、削除後に設定の保存が失敗した場合も再取得させる。
        if let UpdateState::Available {
            latest, payload, ..
        } = &mut *state
        {
            if matches!(payload, PayloadState::Ready { .. })
                && Version::parse(latest).is_ok_and(|version| !channel.includes(&version))
            {
                *payload = PayloadState::NotReady;
                self.notify_state_changed();
            }
        }
        self.remove_excluded_downloads(channel).map_err(|error| {
            LbError::Internal(format!("Failed to remove downloaded updates: {error}"))
        })?;
        SettingsStorage::new(pool.clone())
            .set_audited(
                actor,
                KEY_UPDATE_CHANNEL,
                Some(previous.as_str()),
                Some(channel.as_str()),
            )
            .await?;

        // 進行中の取得はここで止まり、確認の結果は採用されなくなる
        self.inner.selection.send_modify(|selection| {
            selection.channel = channel;
            selection.switches += 1;
        });
        // 前の候補への適用の承認を、別の版へ持ち越さない
        let _ = self.take_apply_request();
        *state = UpdateState::UpToDate { checked_at: None };
        // 前の候補の通知が後から届かないよう、ロックの中で知らせる
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        notify_tray_up_to_date(&self.inner.tray_proxy).await;
        drop(state);
        self.notify_state_changed();
        Ok(true)
    }

    /// 切り替えた後の確認。失敗も状態に残し、「最新」と見せない
    pub async fn check_after_switch(&self) {
        let selection = self.selection();
        match self.check_only(true).await {
            Ok(UpdateState::Available { .. }) => self.download_background(),
            Ok(_) => {}
            Err(error) => {
                self.record_check_failure(selection, error.to_string())
                    .await
            }
        }
        self.notify_state_changed();
    }

    /// 取得済みの配布物のうち、チャンネルの範囲から外れたものを消す
    ///
    /// 実行中の版のフォルダーと、更新の失敗を調べるための記録は残す。消す間にチャンネルが切り替わって
    /// 必要な配布物まで消すことがないよう、状態のロックを持って呼ぶ。
    pub(super) fn discard_excluded_downloads(&self, _locked: &UpdateState) {
        if let Err(error) = self.remove_excluded_downloads(self.channel()) {
            tracing::warn!("Failed to remove downloaded updates: {error}");
        }
    }

    fn remove_excluded_downloads(&self, channel: UpdateChannel) -> std::io::Result<()> {
        let entries = match fs::read_dir(&self.inner.updates_dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name();
            let Some(version) = name.to_str().and_then(|name| Version::parse(name).ok()) else {
                continue;
            };
            if channel.includes(&version) || version == self.inner.current_version {
                continue;
            }
            remove_all_but_log(&entry.path())?;
        }
        Ok(())
    }
}
