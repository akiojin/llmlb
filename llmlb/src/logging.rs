//! ロギング初期化ユーティリティ
//!
//! `tracing` による構造化ロギングを標準出力とJSONライン形式ファイルへ出力する。

use chrono::Utc;
use std::{
    env, fs,
    io::{self, Error, ErrorKind},
    path::{Path, PathBuf},
    sync::OnceLock,
};
use tracing_appender::{
    non_blocking,
    non_blocking::WorkerGuard,
    rolling::{RollingFileAppender, Rotation},
};
use tracing_subscriber::{fmt, layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

/// ログファイルベース名（JSON Lines）
pub const LOG_FILE_BASE: &str = "llmlb.jsonl";

const LOG_SUBDIR: &str = "logs";
const DEFAULT_DATA_DIR: &str = ".llmlb";
const DEFAULT_RETENTION_DAYS: u32 = 7;

// 環境変数名（新しい名前）
const LLMLB_LOG_DIR_ENV: &str = "LLMLB_LOG_DIR";
const LLMLB_LOG_LEVEL_ENV: &str = "LLMLB_LOG_LEVEL";
const LLMLB_LOG_RETENTION_DAYS_ENV: &str = "LLMLB_LOG_RETENTION_DAYS";
// レガシー環境変数（非推奨）
const LEGACY_LOG_DIR_ENV: &str = "LLM_LOG_DIR";
const LEGACY_LOG_LEVEL_ENV: &str = "LLM_LOG_LEVEL";
const LEGACY_DATA_DIR_ENV: &str = "LLMLB_DATA_DIR";
const LEGACY_LOG_RETENTION_DAYS_ENV: &str = "LLM_LOG_RETENTION_DAYS";
const ALT_LEVEL_ENV: &str = "RUST_LOG";

static LOGGER_GUARD: OnceLock<Result<LoggerGuard, io::Error>> = OnceLock::new();

struct LoggerGuard {
    _file_guard: WorkerGuard,
}

/// ログ出力を初期化する。
pub fn init() -> io::Result<()> {
    match LOGGER_GUARD.get_or_init(configure_logger) {
        Ok(_) => Ok(()),
        Err(err) => Err(io::Error::new(err.kind(), err.to_string())),
    }
}

/// ログディレクトリのパスを返す。
pub fn log_dir() -> io::Result<PathBuf> {
    // 新しい環境変数名を優先
    if let Ok(dir) = env::var(LLMLB_LOG_DIR_ENV) {
        return Ok(PathBuf::from(dir));
    }

    // レガシー環境変数（非推奨）をチェック
    if let Ok(dir) = env::var(LEGACY_LOG_DIR_ENV) {
        tracing::warn!(
            "Environment variable '{}' is deprecated, use '{}' instead",
            LEGACY_LOG_DIR_ENV,
            LLMLB_LOG_DIR_ENV
        );
        return Ok(PathBuf::from(dir));
    }

    // レガシーデータディレクトリをチェック
    if let Ok(dir) = env::var(LEGACY_DATA_DIR_ENV) {
        return Ok(PathBuf::from(dir).join(LOG_SUBDIR));
    }

    // デフォルト: ~/.llmlb/logs
    let home = env::var("HOME")
        .or_else(|_| env::var("USERPROFILE"))
        .map_err(|_| Error::new(ErrorKind::NotFound, "Failed to resolve home directory"))?;

    Ok(PathBuf::from(home).join(DEFAULT_DATA_DIR).join(LOG_SUBDIR))
}

/// ログファイルを切り替える間隔と、ファイル名に付ける日付の形式。
struct RollingSchedule {
    rotation: Rotation,
    date_format: &'static str,
}

/// 日次の切り替え（`llmlb.jsonl.YYYY-MM-DD`）
const DAILY: RollingSchedule = RollingSchedule {
    rotation: Rotation::DAILY,
    date_format: "%Y-%m-%d",
};

/// 今日（UTC）のログファイルのパスを返す。
pub fn log_file_path() -> io::Result<PathBuf> {
    Ok(current_log_file(&log_dir()?, &DAILY))
}

fn current_log_file(log_dir: &Path, schedule: &RollingSchedule) -> PathBuf {
    // `tracing-appender` は UTC で切り替えるため、読む側も UTC で日付を求める
    let date = Utc::now().format(schedule.date_format);
    log_dir.join(format!("{LOG_FILE_BASE}.{date}"))
}

/// 保持日数を取得する。
fn get_retention_days() -> u32 {
    // 新しい環境変数名を優先
    if let Ok(val) = env::var(LLMLB_LOG_RETENTION_DAYS_ENV) {
        if let Ok(days) = val.parse() {
            return days;
        }
    }

    // レガシー環境変数をチェック
    if let Ok(val) = env::var(LEGACY_LOG_RETENTION_DAYS_ENV) {
        if let Ok(days) = val.parse() {
            // Note: ログ初期化前なのでwarningはスキップ
            return days;
        }
    }

    DEFAULT_RETENTION_DAYS
}

/// 保持日数に相当するファイル数を返す（現在のファイル + その前の `retention_days` 日分）。
///
/// `tracing-appender` は起動時にも「上限 - 1」件まで減らしてからファイルを開く。
/// 上限が 1 だと再起動のたびに今日のログまで消えるため、最低 2 件とする。
fn max_log_files(retention_days: u32) -> usize {
    (retention_days as usize).max(1).saturating_add(1)
}

/// 日付が変わると次のファイルへ切り替え、上限を超えた古いファイルを消す書き込み先を開く。
fn open_log_writer(
    log_dir: &Path,
    schedule: RollingSchedule,
    retention_days: u32,
) -> io::Result<RollingFileAppender> {
    fs::create_dir_all(log_dir)?;
    RollingFileAppender::builder()
        .rotation(schedule.rotation)
        .filename_prefix(LOG_FILE_BASE)
        .max_log_files(max_log_files(retention_days))
        .build(log_dir)
        .map_err(Error::other)
}

fn configure_logger() -> io::Result<LoggerGuard> {
    let log_path = log_file_path()?;
    let writer = open_log_writer(&log_dir()?, DAILY, get_retention_days())?;
    let (file_writer, file_guard) = non_blocking(writer);

    // 環境変数からログレベルを取得（優先順位: LLMLB_LOG_LEVEL > LLM_LOG_LEVEL > RUST_LOG）
    let env_filter = EnvFilter::try_from_env(LLMLB_LOG_LEVEL_ENV)
        .or_else(|_| EnvFilter::try_from_env(LEGACY_LOG_LEVEL_ENV))
        .or_else(|_| EnvFilter::try_from_env(ALT_LEVEL_ENV))
        .unwrap_or_else(|_| EnvFilter::new("info"));

    // ファイル出力レイヤー（JSON形式）
    let file_layer = fmt::layer()
        .json()
        .with_writer(file_writer)
        .with_current_span(false)
        .with_span_list(false)
        .with_target(true)
        .with_file(false)
        .with_line_number(false);

    // 標準出力レイヤー（人間が読みやすい形式）
    let stdout_layer = fmt::layer()
        .with_target(true)
        .with_file(false)
        .with_line_number(false);

    tracing_subscriber::registry()
        .with(env_filter)
        .with(file_layer)
        .with(stdout_layer)
        .try_init()
        .map_err(Error::other)?;

    tracing::info!(
        category = "system",
        "LLM Load Balancer logs initialized: {}",
        log_path.display()
    );

    Ok(LoggerGuard {
        _file_guard: file_guard,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Timelike;
    use serial_test::serial;
    use std::io::Write;

    #[test]
    #[serial]
    fn test_log_dir_uses_new_env() {
        let temp_dir = tempfile::tempdir().unwrap();
        env::remove_var(LEGACY_DATA_DIR_ENV);
        env::remove_var(LEGACY_LOG_DIR_ENV);
        env::set_var(LLMLB_LOG_DIR_ENV, temp_dir.path());
        let dir = log_dir().unwrap();
        assert_eq!(dir, temp_dir.path());
        env::remove_var(LLMLB_LOG_DIR_ENV);
    }

    #[test]
    #[serial]
    fn test_log_dir_uses_legacy_env() {
        let temp_dir = tempfile::tempdir().unwrap();
        env::remove_var(LLMLB_LOG_DIR_ENV);
        env::remove_var(LEGACY_LOG_DIR_ENV);
        env::set_var(LEGACY_DATA_DIR_ENV, temp_dir.path());
        let dir = log_dir().unwrap();
        assert_eq!(dir, temp_dir.path().join(LOG_SUBDIR));
        env::remove_var(LEGACY_DATA_DIR_ENV);
    }

    #[test]
    #[serial]
    fn test_log_file_path_contains_date() {
        let temp_dir = tempfile::tempdir().unwrap();
        env::remove_var(LEGACY_DATA_DIR_ENV);
        env::remove_var(LEGACY_LOG_DIR_ENV);
        env::set_var(LLMLB_LOG_DIR_ENV, temp_dir.path());
        let path = log_file_path().unwrap();
        let filename = path.file_name().unwrap().to_str().unwrap();
        assert!(
            filename.starts_with(LOG_FILE_BASE),
            "filename should start with {}: got {}",
            LOG_FILE_BASE,
            filename
        );
        // 書き込み側（tracing-appender）は UTC で日付を切り替えるため、閲覧側も UTC に合わせる
        let today = Utc::now().format("%Y-%m-%d").to_string();
        assert!(
            filename.ends_with(&today),
            "filename should end with today's UTC date: got {}",
            filename
        );
        env::remove_var(LLMLB_LOG_DIR_ENV);
    }

    fn log_file_names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    /// 条件が成り立つまで待つ。待つ時間は条件だけで決まり、間隔は結果に影響しない。
    fn poll_until(condition: impl Fn() -> bool) {
        while !condition() {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }

    /// `previous` より後の作成日時を持つファイルを作る。
    ///
    /// 古いファイルは作成日時の順に消えるため、時刻の刻みが粗いファイルシステムでも
    /// 同じ日時にならないよう、確認用ファイルの日時が進んでから作る。確認用には毎回
    /// 別の名前を使う（NTFS は同名で作り直すと、前の作成日時を引き継ぐ）。
    fn write_file_with_distinct_creation_time(path: &Path, previous: Option<&Path>) {
        if let Some(previous) = previous {
            wait_until_creation_time_advances(previous);
        }
        fs::write(path, "old\n").unwrap();
    }

    /// これから作るファイルの作成日時が、`previous` より後になるまで待つ。
    fn wait_until_creation_time_advances(previous: &Path) {
        let created = |path: &Path| fs::metadata(path).unwrap().created().ok();
        let Some(previous_time) = created(previous) else {
            return;
        };
        let probes = tempfile::tempdir_in(previous.parent().unwrap()).unwrap();
        for i in 0.. {
            let probe = probes.path().join(i.to_string());
            fs::write(&probe, "").unwrap();
            if created(&probe) > Some(previous_time) {
                break;
            }
        }
    }

    // Issue #1068: 起動したまま切り替えの境界をまたいでも、書き込み先と閲覧側のファイルが一致し、
    // 上限を超えた古いファイルが消えること。
    //
    // 日付の変わり目は待てないため、本番と同じ処理を 1 分間隔で動かして境界をまたぐ（最長 1 分）。
    #[test]
    fn test_writer_and_reader_follow_the_rolling_boundary() {
        const MINUTELY: RollingSchedule = RollingSchedule {
            rotation: Rotation::MINUTELY,
            date_format: "%Y-%m-%d-%H-%M",
        };
        let entry = |message: &str| format!("{{\"fields\":{{\"message\":\"{message}\"}}}}\n");
        let read = |path: &Path| -> Vec<String> {
            crate::common::log::tail_json_logs(path, 10)
                .unwrap()
                .into_iter()
                .filter_map(|entry| entry.message)
                .collect()
        };

        let temp_dir = tempfile::tempdir().unwrap();
        let dir = temp_dir.path();
        let expired = dir.join(format!("{LOG_FILE_BASE}.2020-01-01-00-00"));
        write_file_with_distinct_creation_time(&expired, None);
        // 日時が同じだと、境界で古いファイルではなく現在のファイルが消えることがある
        wait_until_creation_time_advances(&expired);

        // 境界の直前に始めると、書き込みと確認の間に分が変わるため避ける
        poll_until(|| Utc::now().second() < 58);
        // 保持 1 日 = 現在のファイルと、その前の 1 つ
        let mut writer = open_log_writer(dir, MINUTELY, 1).unwrap();
        writer.write_all(entry("before").as_bytes()).unwrap();
        writer.flush().unwrap();
        let before = current_log_file(dir, &MINUTELY);
        assert_eq!(read(&before), ["before"]);
        assert!(expired.exists(), "上限以内のファイルは残る");

        poll_until(|| current_log_file(dir, &MINUTELY) != before);
        writer.write_all(entry("after").as_bytes()).unwrap();
        writer.flush().unwrap();

        let after = current_log_file(dir, &MINUTELY);
        assert_eq!(read(&after), ["after"]);
        assert_eq!(read(&before), ["before"]);
        assert!(!expired.exists(), "上限を超えた古いファイルは消える");
    }

    // Issue #1068: 保持数の上限を超えたら、古いものから消えること
    #[test]
    fn test_oldest_log_files_are_removed_beyond_the_limit() {
        let temp_dir = tempfile::tempdir().unwrap();
        let dir = temp_dir.path();
        let mut previous = None;
        for day in 1..=5 {
            let path = dir.join(format!("{LOG_FILE_BASE}.2020-01-0{day}"));
            write_file_with_distinct_creation_time(&path, previous.as_deref());
            previous = Some(path);
        }
        fs::write(dir.join("unrelated.txt"), "keep").unwrap();

        // 保持 3 日 = 今日のファイルと、その前の 3 つ
        let _writer = open_log_writer(dir, DAILY, 3).unwrap();

        let today = current_log_file(dir, &DAILY);
        assert_eq!(
            log_file_names(dir),
            [
                format!("{LOG_FILE_BASE}.2020-01-03"),
                format!("{LOG_FILE_BASE}.2020-01-04"),
                format!("{LOG_FILE_BASE}.2020-01-05"),
                today.file_name().unwrap().to_str().unwrap().to_string(),
                "unrelated.txt".to_string(),
            ]
        );
    }

    // Issue #1068: 保持日数を 0 にしても、再起動で今日のログが消えないこと
    #[test]
    fn test_restart_keeps_todays_log_with_zero_retention() {
        let temp_dir = tempfile::tempdir().unwrap();
        let dir = temp_dir.path();
        for line in ["first\n", "second\n"] {
            let mut writer = open_log_writer(dir, DAILY, 0).unwrap();
            writer.write_all(line.as_bytes()).unwrap();
            writer.flush().unwrap();
        }
        assert_eq!(
            fs::read_to_string(current_log_file(dir, &DAILY)).unwrap(),
            "first\nsecond\n"
        );
    }

    #[test]
    #[serial]
    fn test_get_retention_days_default() {
        env::remove_var(LLMLB_LOG_RETENTION_DAYS_ENV);
        env::remove_var(LEGACY_LOG_RETENTION_DAYS_ENV);
        assert_eq!(get_retention_days(), DEFAULT_RETENTION_DAYS);
    }

    #[test]
    #[serial]
    fn test_get_retention_days_from_env() {
        env::set_var(LLMLB_LOG_RETENTION_DAYS_ENV, "14");
        env::remove_var(LEGACY_LOG_RETENTION_DAYS_ENV);
        assert_eq!(get_retention_days(), 14);
        env::remove_var(LLMLB_LOG_RETENTION_DAYS_ENV);
    }
}
