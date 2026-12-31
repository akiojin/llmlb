//! 更新ペイロードの準備フェーズ。
//!
//! ダウンロード済みアーティファクトの検証・展開・適用プラン選定を行い、
//! 適用可能な PayloadKind を確定する。準備失敗は状態へ記録する。

use super::channel::Selection;
use super::download::{
    asset_name_from_url, download_to_path, extract_archive, find_extracted_binary, ProgressCallback,
};
use super::manager::ApplyRequest;
use super::platform::{choose_apply_plan, is_dir_writable, ApplyPlan, Platform};
#[cfg(any(target_os = "windows", target_os = "macos"))]
use super::tray::notify_tray_ready;
use super::{PayloadKind, PayloadState, UpdateManager, UpdateState};
use anyhow::{anyhow, Context, Result};
use chrono::Utc;
use std::fs;
use std::path::{Path, PathBuf};

impl UpdateManager {
    /// 見つかっている版の配布物を準備する
    pub(super) async fn ensure_payload_ready(&self) -> Result<PayloadKind> {
        self.prepare_offered(None).await
    }

    /// 承認された版の配布物を準備する。見つかっている版が承認と違えば、取得もしない
    pub(super) async fn ensure_approved_payload_ready(
        &self,
        request: &ApplyRequest,
    ) -> Result<PayloadKind> {
        self.prepare_offered(Some(request)).await
    }

    async fn prepare_offered(&self, request: Option<&ApplyRequest>) -> Result<PayloadKind> {
        let (selection, latest, release_url, portable, installer) = {
            let mut st = self.inner.state.write().await;
            if let Some(request) = request {
                self.check_request(request, &st)?;
                if let Some(schedule) = &request.schedule {
                    self.inner.schedule_store.begin_attempt(schedule)?;
                }
            }
            let UpdateState::Available {
                latest,
                release_url,
                portable_asset_url,
                installer_asset_url,
                payload,
                ..
            } = &mut *st
            else {
                return Err(anyhow!("No update is available"));
            };
            if let PayloadState::Ready { kind } = payload {
                return Ok(kind.clone());
            }
            *payload = PayloadState::Downloading {
                started_at: Utc::now(),
                downloaded_bytes: None,
                total_bytes: None,
            };
            (
                self.selection(),
                latest.clone(),
                release_url.clone(),
                portable_asset_url.clone(),
                installer_asset_url.clone(),
            )
        };

        let mut switched = self.inner.selection.subscribe();
        let prepared = tokio::select! {
            prepared = self.prepare_payload(selection, &latest, &release_url, portable, installer) => Some(prepared),
            _ = switched.wait_for(|now| *now != selection) => None,
        };
        let Some(prepared) = prepared else {
            // 切替の側の削除は、書込み中のファイルを消せないことがあるため、ここでも消す
            self.discard_excluded_downloads(&*self.inner.state.read().await);
            return Err(anyhow!("The update channel was changed"));
        };
        match prepared {
            Ok(kind) => self.register_payload(selection, &latest, kind).await,
            Err(err) => {
                // 準備のどこで失敗しても `Downloading` を残さず、失敗理由を表示できるようにする (#760)。
                self.set_payload_error(selection, &latest, format!("{err:#}"))
                    .await;
                Err(err)
            }
        }
    }

    /// 準備の完了を、取得を始めた候補に登録する。
    pub(super) async fn register_payload(
        &self,
        selection: Selection,
        latest: &str,
        kind: PayloadKind,
    ) -> Result<PayloadKind> {
        let mut st = self.inner.state.write().await;
        let Some(payload) = self.payload_of(&mut st, selection, latest) else {
            self.discard_excluded_downloads(&st);
            return Err(anyhow!("The available update is no longer v{latest}"));
        };
        // 切替が配布物を削除した後に設定保存で失敗すると、選択と版は変わらない。
        // 切替と同じロック内で、適用に使うファイルが残っていることも確認する。
        let path = match &kind {
            PayloadKind::Portable { binary_path } => binary_path,
            PayloadKind::Installer { installer_path, .. } => installer_path,
        };
        if !Path::new(path).is_file() {
            *payload = PayloadState::NotReady;
            self.notify_state_changed();
            return Err(anyhow!(
                "The prepared update file for v{latest} is unavailable: {path}"
            ));
        }
        *payload = PayloadState::Ready { kind: kind.clone() };
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        notify_tray_ready(&self.inner.tray_proxy).await;
        Ok(kind)
    }

    /// 適用プランを選び、アーティファクトをダウンロード・展開して PayloadKind を確定する。
    async fn prepare_payload(
        &self,
        selection: Selection,
        latest: &str,
        release_url: &str,
        portable: Option<String>,
        installer: Option<String>,
    ) -> Result<PayloadKind> {
        let platform = Platform::detect()?;
        let current_exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("llmlb"));
        let plan = choose_apply_plan(
            &platform,
            &current_exe,
            portable.as_deref(),
            installer.as_deref(),
        );

        let Some(plan) = plan else {
            let dir = current_exe.parent().unwrap_or_else(|| Path::new("."));
            let writable = is_dir_writable(dir).unwrap_or(false);
            let msg = if !writable && installer.is_none() {
                format!(
                    "Automatic update is not supported because '{}' is not writable. Please reinstall from: {}",
                    dir.display(),
                    release_url
                )
            } else {
                format!(
                    "No suitable update asset found for this platform. Please download from: {}",
                    release_url
                )
            };
            return Err(anyhow!(msg));
        };

        let update_dir = self.inner.updates_dir.join(latest);
        fs::create_dir_all(&update_dir).ok();

        let (manager, version) = (self.clone(), latest.to_string());
        let progress_cb: ProgressCallback = Box::new(move |downloaded, total| {
            if let Ok(mut st) = manager.inner.state.try_write() {
                if let Some(payload) = manager.payload_of(&mut st, selection, &version) {
                    if matches!(payload, PayloadState::Downloading { .. }) {
                        *payload = PayloadState::Downloading {
                            started_at: Utc::now(),
                            downloaded_bytes: Some(downloaded),
                            total_bytes: total,
                        };
                    }
                }
            }
        });

        let kind = match plan {
            ApplyPlan::Portable { url } => {
                let asset_name =
                    asset_name_from_url(&url).unwrap_or_else(|| "llmlb-update".to_string());
                let archive_path = update_dir.join(&asset_name);
                download_to_path(
                    &self.inner.http_client,
                    &url,
                    &archive_path,
                    Some(progress_cb),
                )
                .await
                .context("Failed to download update payload")?;
                let extract_dir = update_dir.join("extract");
                if extract_dir.exists() {
                    fs::remove_dir_all(&extract_dir).ok();
                }
                fs::create_dir_all(&extract_dir)?;
                extract_archive(&archive_path, &extract_dir)
                    .context("Failed to extract update payload")?;
                let binary_name = platform.binary_name();
                let binary_path = find_extracted_binary(&extract_dir, &binary_name)?
                    .ok_or_else(|| anyhow!("Extracted archive did not contain {binary_name}"))?;
                PayloadKind::Portable {
                    binary_path: binary_path.to_string_lossy().to_string(),
                }
            }
            ApplyPlan::Installer { url, kind } => {
                let asset_name =
                    asset_name_from_url(&url).unwrap_or_else(|| "llmlb-installer".to_string());
                let installer_path = update_dir.join(&asset_name);
                download_to_path(&self.inner.http_client, &url, &installer_path, None)
                    .await
                    .context("Failed to download update installer")?;
                PayloadKind::Installer {
                    installer_path: installer_path.to_string_lossy().to_string(),
                    kind,
                }
            }
        };

        Ok(kind)
    }

    /// 取得を始めたときの候補が残っていれば、その配布物の状態を返す
    fn payload_of<'a>(
        &self,
        state: &'a mut UpdateState,
        selection: Selection,
        version: &str,
    ) -> Option<&'a mut PayloadState> {
        match state {
            UpdateState::Available {
                latest, payload, ..
            } if self.selection() == selection && latest == version => Some(payload),
            _ => None,
        }
    }

    pub(super) async fn set_payload_error(&self, selection: Selection, version: &str, msg: String) {
        let mut st = self.inner.state.write().await;
        if let Some(payload) = self.payload_of(&mut st, selection, version) {
            *payload = PayloadState::Error { message: msg };
        }
    }
}
