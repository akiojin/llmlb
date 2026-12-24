//! GitHub Releases チェックとキャッシュ整合。
//!
//! 最新リリースを照会して UpdateState と update-check.json を更新し、
//! キャッシュからの復元やチェック失敗の記録を担う。ダウンロードは行わない。

use super::cache::{load_cache, save_cache, UpdateCacheFile};
use super::channel::{select_release, Selection, UpdateChannel};
use super::github::ReleaseSource;
use super::platform::{has_applicable_asset, is_dir_writable, select_assets, Platform};
#[cfg(any(target_os = "windows", target_os = "macos"))]
use super::tray::{notify_tray_available, notify_tray_failed, notify_tray_up_to_date};
use super::{PayloadState, UpdateManager, UpdateState};
use anyhow::{Context, Result};
use chrono::Utc;
use semver::Version;
use std::time::Duration;

/// 一覧は正式版1件より大きく、取得に時間がかかる
const RELEASE_LIST_TIMEOUT: Duration = Duration::from_secs(10);

impl UpdateManager {
    /// Check GitHub for a newer release (synchronous, no download).
    ///
    /// This only queries the GitHub Releases API and updates the internal
    /// state.  It intentionally does **not** start downloading the payload so
    /// the caller can return a fast response.
    pub async fn check_only(&self, force: bool) -> Result<UpdateState> {
        let selection = self.selection();
        if !force {
            if let Some(cache) = self.fresh_check(selection) {
                self.apply_cache(selection, cache).await?;
                return Ok(self.state().await);
            }
        }

        match self.fetch_check(selection, Duration::from_secs(5)).await {
            Ok(result) => self.adopt_check(selection, result).await?,
            // The channel changed meanwhile; this failure says nothing about the new one.
            Err(_) if self.selection() != selection => {}
            Err(e) => {
                // GitHub API failure (429 rate limit, timeout, etc.):
                // preserve existing Available state (especially payload: Ready)
                // or fall back to a cached update.
                tracing::warn!("GitHub API failed, falling back to cache: {e}");
                if !matches!(self.state().await, UpdateState::Available { .. }) {
                    // A cached "no update" does not show that llmlb is up to date now.
                    let Some(cache) = self
                        .cached_check(selection)
                        .filter(|cache| self.offers_update(cache))
                    else {
                        return Err(e);
                    };
                    self.apply_cache(selection, cache).await?;
                }
                // 前に見つけた候補は残すが、RC版を選んだ環境では確認できたと答えない。
                // 正式版だけの環境は、これまでどおり保存済みの結果で答える。
                if selection.channel == UpdateChannel::ReleaseCandidates {
                    return Err(e);
                }
            }
        }
        Ok(self.state().await)
    }

    /// 起動時と定期の確認
    pub(super) async fn background_check(&self) {
        let selection = self.selection();
        let Err(error) = self.check_and_maybe_download(false).await else {
            return;
        };
        tracing::warn!("update check failed: {error}");
        // RC版を選んだ環境では、確認できていないことを「最新」と見せない。
        // 正式版だけの環境は、外部へ接続できない場所でも使われるため、これまでどおり記録だけにする。
        if selection.channel == UpdateChannel::ReleaseCandidates {
            self.record_check_failure(selection, error.to_string())
                .await;
            self.notify_state_changed();
        }
    }

    pub(super) async fn check_and_maybe_download(&self, force: bool) -> Result<()> {
        self.refresh(force).await?;
        // Background download (best-effort).
        if matches!(self.state().await, UpdateState::Available { .. }) {
            let _ = self.ensure_payload_ready().await;
        }
        Ok(())
    }

    /// 確認だけを行い、結果を状態と通知領域に反映する
    pub(super) async fn refresh(&self, force: bool) -> Result<()> {
        let selection = self.selection();
        let fresh = if force {
            None
        } else {
            self.fresh_check(selection)
        };
        match fresh {
            Some(cache) => {
                self.apply_cache(selection, cache).await?;
                #[cfg(any(target_os = "windows", target_os = "macos"))]
                self.notify_tray_state().await;
            }
            None => {
                let timeout = Duration::from_secs(if force { 10 } else { 2 });
                let result = self.fetch_check(selection, timeout).await?;
                self.adopt_check(selection, result).await?;
            }
        }
        Ok(())
    }

    /// 選択中のチャンネルで確認し、保存する形の結果にする
    async fn fetch_check(
        &self,
        selection: Selection,
        timeout: Duration,
    ) -> Result<UpdateCacheFile> {
        let channel = selection.channel;
        let mut source = ReleaseSource {
            client: &self.inner.http_client,
            owner: &self.inner.owner,
            repo: &self.inner.repo,
            api_base_url: self.inner.github_api_base_url.as_deref(),
            timeout,
        };
        let platform = Platform::detect()?;
        let current = &self.inner.current_version;
        let selected = match channel {
            UpdateChannel::Stable => {
                select_release(channel, current, vec![source.latest().await?], |_| true)
            }
            UpdateChannel::ReleaseCandidates => {
                source.timeout = timeout.max(RELEASE_LIST_TIMEOUT);
                let replaceable = std::env::current_exe()
                    .ok()
                    .and_then(|exe| is_dir_writable(exe.parent()?).ok())
                    .unwrap_or(false);
                select_release(channel, current, source.recent().await?, |release| {
                    has_applicable_asset(release, &platform, replaceable)
                })
            }
        };
        let mut result = UpdateCacheFile {
            last_checked_at: Utc::now(),
            latest_version: None,
            release_url: None,
            portable_asset_url: None,
            installer_asset_url: None,
        };
        if let Some((latest, release)) = selected {
            let (portable, installer) = select_assets(&release, &platform);
            result.latest_version = Some(latest.to_string());
            result.release_url = Some(release.html_url);
            result.portable_asset_url = portable.map(|asset| asset.browser_download_url);
            result.installer_asset_url = installer.map(|asset| asset.browser_download_url);
        }
        Ok(result)
    }

    /// 確認の結果を採用して保存する。確認中に切り替わったか、更新が始まっていたら捨てる
    async fn adopt_check(&self, selection: Selection, result: UpdateCacheFile) -> Result<()> {
        let next = self.state_from(&result)?;
        {
            let mut state = self.inner.state.write().await;
            if self.selection() != selection || state.is_in_progress() {
                return Ok(());
            }
            save_cache(&self.cache_path(selection.channel), result)?;
            *state = next;
        }
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        self.notify_tray_state().await;
        Ok(())
    }

    #[cfg(any(target_os = "windows", target_os = "macos"))]
    async fn notify_tray_state(&self) {
        // 切替の通知と前後しないよう、ロックを持ったまま知らせる
        let state = self.inner.state.read().await;
        match &*state {
            UpdateState::Available {
                latest,
                release_url,
                ..
            } => {
                notify_tray_available(&self.inner.tray_proxy, latest.clone(), release_url.clone())
                    .await
            }
            UpdateState::UpToDate { .. } => notify_tray_up_to_date(&self.inner.tray_proxy).await,
            _ => {}
        }
    }

    /// 同じチャンネルで確認した、保存済みの結果。範囲外の版や読めない版数を含むものは使わない
    pub(super) fn cached_check(&self, selection: Selection) -> Option<UpdateCacheFile> {
        load_cache(&self.cache_path(selection.channel))
            .ok()
            .flatten()
            .filter(|cache| {
                cache.latest_version.as_deref().is_none_or(|version| {
                    Version::parse(version).is_ok_and(|v| selection.channel.includes(&v))
                })
            })
    }

    fn fresh_check(&self, selection: Selection) -> Option<UpdateCacheFile> {
        self.cached_check(selection).filter(|cache| {
            let age = Utc::now().signed_duration_since(cache.last_checked_at);
            age.to_std().unwrap_or(Duration::MAX) < self.inner.ttl
        })
    }

    fn offers_update(&self, cache: &UpdateCacheFile) -> bool {
        matches!(self.state_from(cache), Ok(UpdateState::Available { .. }))
    }

    /// 保存済みの結果を状態に反映する。切り替わったか、更新が始まっていたら何もしない
    pub(super) async fn apply_cache(
        &self,
        selection: Selection,
        cache: UpdateCacheFile,
    ) -> Result<()> {
        let next = self.state_from(&cache)?;
        let mut state = self.inner.state.write().await;
        if self.selection() == selection && !state.is_in_progress() {
            *state = next;
        }
        Ok(())
    }

    fn state_from(&self, cache: &UpdateCacheFile) -> Result<UpdateState> {
        let up_to_date = UpdateState::UpToDate {
            checked_at: Some(cache.last_checked_at),
        };
        let Some(latest) = cache.latest_version.as_deref().filter(|v| !v.is_empty()) else {
            return Ok(up_to_date);
        };
        let latest = Version::parse(latest).context("cached latest_version is invalid")?;
        if latest <= self.inner.current_version {
            return Ok(up_to_date);
        }
        let release_url = cache.release_url.clone().unwrap_or_else(|| {
            format!(
                "https://github.com/{}/{}/releases/tag/v{latest}",
                self.inner.owner, self.inner.repo
            )
        });
        Ok(UpdateState::Available {
            current: self.inner.current_version.to_string(),
            latest: latest.to_string(),
            release_url,
            portable_asset_url: cache.portable_asset_url.clone(),
            installer_asset_url: cache.installer_asset_url.clone(),
            payload: PayloadState::NotReady,
            checked_at: cache.last_checked_at,
        })
    }

    /// Record an update check failure.
    ///
    /// Preserves an already-discovered `Available` state even if a subsequent
    /// manual check temporarily fails, and an update in progress. Does nothing
    /// if the channel was switched after `selection` was taken.
    pub async fn record_check_failure(&self, selection: Selection, message: String) {
        {
            let mut st = self.inner.state.write().await;
            if self.selection() != selection || st.is_in_progress() {
                return;
            }
            // Keep an already discovered update actionable even if a subsequent
            // manual check temporarily fails (e.g., transient GitHub outage).
            if matches!(&*st, UpdateState::Available { .. }) {
                return;
            }

            let (latest, release_url) = match &*st {
                UpdateState::Failed {
                    latest,
                    release_url,
                    ..
                } => (latest.clone(), release_url.clone()),
                _ => (None, None),
            };

            *st = UpdateState::Failed {
                latest,
                release_url,
                message: message.clone(),
                failed_at: Utc::now(),
            };
            #[cfg(any(target_os = "windows", target_os = "macos"))]
            notify_tray_failed(&self.inner.tray_proxy, message).await;
        }
    }
}
