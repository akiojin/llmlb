//! Update schedule management.
//!
//! Provides schedule persistence (JSON file) and the `UpdateSchedule` type used by
//! the schedule API and the background scheduler loop.

use super::channel::targets_release_candidate;
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

/// Schedule mode for an update.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleMode {
    /// Apply immediately.
    Immediate,
    /// Apply when inference is idle (in_flight == 0).
    Idle,
    /// Apply at a specific time.
    Scheduled,
}

/// A persisted update schedule.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateSchedule {
    /// Schedule mode.
    pub mode: ScheduleMode,
    /// Target time (only meaningful for `Scheduled` mode).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scheduled_at: Option<DateTime<Utc>>,
    /// Who created the schedule.
    pub scheduled_by: String,
    /// Target version to apply.
    pub target_version: String,
    /// When the schedule was created.
    pub created_at: DateTime<Utc>,
}

/// 予約の保存先
///
/// 切戻した旧版は `update-schedule.json` を読み、対象の版を確かめずに即時の予約を適用する。
/// そのため、RC版の予約は旧版が読まないファイルに置く。
#[derive(Debug, Clone)]
pub struct ScheduleStore {
    stable: PathBuf,
    candidate: PathBuf,
    processing: PathBuf,
    active: Arc<Mutex<Option<UpdateSchedule>>>,
}

impl ScheduleStore {
    /// Create a new schedule store writing to `data_dir`.
    pub fn new(data_dir: &Path) -> Self {
        Self {
            stable: data_dir.join("update-schedule.json"),
            candidate: data_dir.join("update-schedule-rc.json"),
            processing: data_dir.join("update-schedule.processing"),
            active: Arc::default(),
        }
    }

    /// Load the current schedule (if any).
    pub fn load(&self) -> Result<Option<UpdateSchedule>> {
        let active = self.active.lock().unwrap();
        if let Some(schedule) = active.as_ref() {
            return Ok(Some(schedule.clone()));
        }
        self.load_pending()
    }

    fn load_pending(&self) -> Result<Option<UpdateSchedule>> {
        for path in [&self.candidate, &self.stable] {
            if !path.try_exists()? {
                continue;
            }
            let content = fs::read_to_string(path)
                .with_context(|| format!("Failed to read {}", path.display()))?;
            if !content.trim().is_empty() {
                return serde_json::from_str(&content)
                    .map(Some)
                    .with_context(|| format!("Failed to parse {}", path.display()));
            }
        }
        Ok(None)
    }

    fn path_for(&self, schedule: &UpdateSchedule) -> &Path {
        if targets_release_candidate(schedule) {
            &self.candidate
        } else {
            &self.stable
        }
    }

    // 取得中も表示と取消しを可能にする。再起動後は処理中のファイルを復元しない。
    pub(super) fn begin_attempt(&self, schedule: &UpdateSchedule) -> Result<()> {
        let mut active = self.active.lock().unwrap();
        anyhow::ensure!(active.is_none(), "Update schedule already in progress");
        anyhow::ensure!(
            self.load_pending()?.as_ref() == Some(schedule),
            "Update schedule has changed"
        );
        fs::rename(self.path_for(schedule), &self.processing)
            .context("Failed to claim the update schedule")?;
        *active = Some(schedule.clone());
        Ok(())
    }

    // 失敗後はファイルの削除に失敗しても承認を失効させる。
    pub(super) fn discard_failed_attempt(&self, schedule: &UpdateSchedule) -> bool {
        let mut active = self.active.lock().unwrap();
        if active.as_ref() != Some(schedule) {
            return false;
        }
        *active = None;
        if let Err(error) = fs::remove_file(&self.processing) {
            tracing::warn!("Failed to remove the failed update schedule: {error}");
        }
        true
    }

    /// 起動時と監視時は未実行の予約だけを読み、終了済みの予約は削除だけを再試行する。
    pub(super) fn next_pending(&self) -> Result<Option<UpdateSchedule>> {
        let active = self.active.lock().unwrap();
        if active.is_some() {
            return Ok(None);
        }
        if self.processing.try_exists()? {
            fs::remove_file(&self.processing).context("Failed to clean up update schedule")?;
        }
        self.load_pending()
    }

    /// Save a schedule (overwrites any existing one for the same kind of release).
    pub fn save(&self, schedule: &UpdateSchedule) -> Result<()> {
        let path = self.path_for(schedule);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).ok();
        }
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(schedule)?)?;
        fs::rename(tmp, path)?;
        Ok(())
    }

    /// Remove the schedule that [`ScheduleStore::load`] returns.
    ///
    /// 旧版へ戻している間に作られた正式版の予約があれば、RC版の予約を消した後に現れる。
    pub fn remove(&self) -> Result<bool> {
        let mut active = self.active.lock().unwrap();
        if active.is_some() {
            fs::remove_file(&self.processing).context("Failed to remove active update schedule")?;
            *active = None;
            return Ok(true);
        }
        for path in [&self.candidate, &self.stable] {
            if !path.try_exists()? {
                continue;
            }
            // 空白だけのファイルは予約とみなさない（`load` と同じ）。読めないものは消せるようにする
            let is_blank = fs::read_to_string(path).is_ok_and(|content| content.trim().is_empty());
            fs::remove_file(path)
                .with_context(|| format!("Failed to remove {}", path.display()))?;
            if !is_blank {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_errors_are_not_missing_schedules() {
        let store = ScheduleStore::new(Path::new("invalid\0path"));
        assert!(store.load().is_err());
        assert!(store.remove().is_err());
    }

    #[test]
    fn active_candidate_can_be_cancelled_without_losing_a_later_schedule() {
        let dir = tempfile::tempdir().unwrap();
        let store = ScheduleStore::new(dir.path());
        let candidate = UpdateSchedule {
            mode: ScheduleMode::Immediate,
            scheduled_at: None,
            scheduled_by: "admin".into(),
            target_version: "6.8.0-rc.2".into(),
            created_at: Utc::now(),
        };
        store.save(&candidate).unwrap();
        store.begin_attempt(&candidate).unwrap();
        assert_eq!(store.next_pending().unwrap(), None);
        assert_eq!(store.load().unwrap().as_ref(), Some(&candidate));
        assert!(store.remove().unwrap());
        let later = UpdateSchedule {
            target_version: "6.8.0".into(),
            ..candidate.clone()
        };
        store.save(&later).unwrap();
        assert!(!store.discard_failed_attempt(&candidate));
        assert!(store.begin_attempt(&candidate).is_err());
        assert_eq!(store.next_pending().unwrap(), Some(later));
    }

    #[test]
    fn schedule_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let store = ScheduleStore::new(dir.path());

        // Initially empty.
        assert!(store.load().unwrap().is_none());

        let schedule = UpdateSchedule {
            mode: ScheduleMode::Scheduled,
            scheduled_at: Some(Utc::now()),
            scheduled_by: "admin".to_string(),
            target_version: "5.1.0".to_string(),
            created_at: Utc::now(),
        };

        store.save(&schedule).unwrap();
        let loaded = store.load().unwrap().expect("should have schedule");
        assert_eq!(loaded.mode, ScheduleMode::Scheduled);
        assert_eq!(loaded.target_version, "5.1.0");
        assert_eq!(loaded.scheduled_by, "admin");
        assert!(loaded.scheduled_at.is_some());

        // Remove
        assert!(store.remove().unwrap());
        assert!(store.load().unwrap().is_none());
        assert!(!store.remove().unwrap());
    }

    /// 読み込みと取消しが、同じ予約を対象にする
    #[test]
    fn removing_skips_a_blank_file_as_loading_does() {
        for blank in ["", " \n"] {
            let dir = tempfile::tempdir().unwrap();
            let store = ScheduleStore::new(dir.path());
            let schedule = UpdateSchedule {
                mode: ScheduleMode::Idle,
                scheduled_at: None,
                scheduled_by: "admin".to_string(),
                target_version: "5.1.0".to_string(),
                created_at: Utc::now(),
            };
            store.save(&schedule).unwrap();
            fs::write(&store.candidate, blank).unwrap();
            assert_eq!(store.load().unwrap(), Some(schedule));
            assert!(store.remove().unwrap());
            assert_eq!(store.load().unwrap(), None);
        }
    }

    /// 読めない予約も、取り消せば先へ進める
    #[test]
    fn an_unreadable_schedule_can_be_removed() {
        let dir = tempfile::tempdir().unwrap();
        let store = ScheduleStore::new(dir.path());
        fs::write(&store.candidate, [0xff, 0xfe]).unwrap();
        assert!(store.load().is_err());
        assert!(store.remove().unwrap());
        assert_eq!(store.load().unwrap(), None);
    }

    #[test]
    fn schedule_immediate_mode() {
        let dir = tempfile::tempdir().unwrap();
        let store = ScheduleStore::new(dir.path());

        let schedule = UpdateSchedule {
            mode: ScheduleMode::Immediate,
            scheduled_at: None,
            scheduled_by: "admin".to_string(),
            target_version: "5.1.0".to_string(),
            created_at: Utc::now(),
        };
        store.save(&schedule).unwrap();
        let loaded = store.load().unwrap().unwrap();
        assert_eq!(loaded.mode, ScheduleMode::Immediate);
        assert!(loaded.scheduled_at.is_none());
    }

    #[test]
    fn schedule_idle_mode() {
        let dir = tempfile::tempdir().unwrap();
        let store = ScheduleStore::new(dir.path());

        let schedule = UpdateSchedule {
            mode: ScheduleMode::Idle,
            scheduled_at: None,
            scheduled_by: "user1".to_string(),
            target_version: "5.2.0".to_string(),
            created_at: Utc::now(),
        };
        store.save(&schedule).unwrap();
        let loaded = store.load().unwrap().unwrap();
        assert_eq!(loaded.mode, ScheduleMode::Idle);
    }

    #[test]
    fn schedule_json_serialization() {
        let schedule = UpdateSchedule {
            mode: ScheduleMode::Scheduled,
            scheduled_at: Some(Utc::now()),
            scheduled_by: "admin".to_string(),
            target_version: "5.1.0".to_string(),
            created_at: Utc::now(),
        };
        let json = serde_json::to_string(&schedule).unwrap();
        assert!(json.contains("\"mode\":\"scheduled\""));
        assert!(json.contains("\"scheduled_at\""));
        let deserialized: UpdateSchedule = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized, schedule);
    }
}
