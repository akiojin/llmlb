//! 更新チャンネル（Issue #1044）の試験。GitHub の応答は試験用のサーバーで返す。

use super::super::channel::{
    candidate_confirmation, load_channel, select_release, version_label, UpdateChannel,
    KEY_UPDATE_CHANNEL,
};
use super::*;
use crate::common::error::LbError;
use crate::db::settings::SettingsStorage;
use serde_json::{json, Value};
use sqlx::SqlitePool;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};
use UpdateChannel::{ReleaseCandidates, Stable};

const ADMIN: &str = "11111111-2222-4333-8444-555555555555";

fn release(tag: &str) -> GitHubRelease {
    GitHubRelease {
        tag_name: tag.to_string(),
        html_url: format!("https://example.com/{tag}"),
        assets: vec![],
    }
}

fn pick(channel: UpdateChannel, current: &str, tags: &[&str]) -> Option<String> {
    select_release(
        channel,
        &Version::parse(current).unwrap(),
        tags.iter().map(|tag| release(tag)).collect(),
        |_| true,
    )
    .map(|(version, _)| version.to_string())
}

#[test]
fn stable_channel_offers_newer_stable_releases_only() {
    assert_eq!(pick(Stable, "6.7.0", &["v6.8.0"]).as_deref(), Some("6.8.0"));
    assert_eq!(pick(Stable, "6.7.0", &["v6.8.0-rc.1"]), None);
    // RC版で動く環境を、古い正式版へ下げない
    assert_eq!(pick(Stable, "6.8.0-rc.2", &["v6.7.0"]), None);
    assert_eq!(
        pick(Stable, "6.8.0-rc.2", &["v6.8.0"]).as_deref(),
        Some("6.8.0")
    );
}

#[test]
fn release_candidate_channel_follows_semver_order() {
    for (current, tags, expected) in [
        ("6.7.0", &["v6.7.0", "v6.8.0-rc.2"][..], Some("6.8.0-rc.2")),
        ("6.7.0", &["v6.8.1", "v6.8.1-rc.3", "v6.8.0"], Some("6.8.1")),
        ("6.7.0", &["v6.9.0", "v6.8.0-rc.9"], Some("6.9.0")),
        // 公開順ではなく、版数の順で選ぶ（rc.10 は rc.9 より新しい）
        (
            "6.8.0-rc.2",
            &["v6.8.0-rc.9", "v6.7.1", "v6.8.0-rc.10"],
            Some("6.8.0-rc.10"),
        ),
        (
            "6.8.0-rc.3",
            &["v6.8.0-rc.3", "v6.8.0-rc.2", "v6.7.0"],
            None,
        ),
        ("6.8.0", &["v6.8.0-rc.9"], None),
        ("6.8.0-rc.3", &["v6.8.0", "v6.8.0-rc.4"], Some("6.8.0")),
    ] {
        assert_eq!(
            pick(ReleaseCandidates, current, tags).as_deref(),
            expected,
            "{current} {tags:?}"
        );
    }
}

#[test]
fn other_prereleases_and_unreadable_tags_are_skipped() {
    assert_eq!(
        pick(
            ReleaseCandidates,
            "6.7.0",
            &[
                "nightly",
                "v7.0.0-beta.1",
                "v7.0.0-rc",
                "v7.0.0-rc.x",
                "v7.0.0-rc.1.2",
                "v7.0.0-rc.1+build",
                "v6.8.0-rc.1",
            ],
        )
        .as_deref(),
        Some("6.8.0-rc.1")
    );
}

#[test]
fn a_release_without_an_applicable_asset_gives_way_to_the_next_newest() {
    let releases = ["v6.8.0-rc.3", "v6.8.0-rc.2", "v6.8.0-rc.1"]
        .map(release)
        .to_vec();
    let picked = select_release(
        ReleaseCandidates,
        &Version::parse("6.7.0").unwrap(),
        releases,
        |release| release.tag_name != "v6.8.0-rc.3",
    );
    assert_eq!(picked.unwrap().1.tag_name, "v6.8.0-rc.2");
}

async fn pool() -> SqlitePool {
    // メモリ上の DB は接続ごとに別になるため、接続を1つに限る
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    crate::db::migrations::run_migrations(&pool).await.unwrap();
    pool
}

#[tokio::test]
async fn a_missing_or_unknown_channel_means_stable_but_a_read_error_does_not() {
    let pool = pool().await;
    let settings = SettingsStorage::new(pool.clone());
    assert_eq!(load_channel(&pool).await.unwrap(), Stable);
    settings
        .set_setting(KEY_UPDATE_CHANNEL, "nightly")
        .await
        .unwrap();
    assert_eq!(load_channel(&pool).await.unwrap(), Stable);
    settings
        .set_setting(KEY_UPDATE_CHANNEL, "release_candidates")
        .await
        .unwrap();
    assert_eq!(load_channel(&pool).await.unwrap(), ReleaseCandidates);
    pool.close().await;
    assert!(matches!(
        load_channel(&pool).await,
        Err(LbError::Database(_))
    ));
}

/// 試験用の GitHub と、一時ディレクトリを使う更新マネージャー
struct World {
    github: MockServer,
    data: tempfile::TempDir,
    pool: SqlitePool,
    manager: UpdateManager,
}

impl World {
    async fn new() -> Self {
        let github = MockServer::start().await;
        let data = tempfile::tempdir().unwrap();
        let manager = Self::start(&github, &data);
        Self {
            github,
            data,
            pool: pool().await,
            manager,
        }
    }

    fn start(github: &MockServer, data: &tempfile::TempDir) -> UpdateManager {
        UpdateManager::new_with_data_dir_and_config(
            reqwest::Client::new(),
            InferenceGate::default(),
            ShutdownController::default(),
            data.path(),
            Some(github.uri()),
        )
        .unwrap()
    }

    /// 再起動する。保存した設定を読み直す
    async fn restart(&mut self) {
        self.manager = Self::start(&self.github, &self.data);
        self.manager
            .restore_channel(load_channel(&self.pool).await.unwrap())
            .await;
    }

    fn release_json(&self, tag: &str) -> Value {
        let platform = Platform::detect().unwrap();
        let assets: Vec<_> = [
            platform.portable_asset_name(),
            platform.installer_asset_name().map(|(name, _)| name),
        ]
        .into_iter()
        .flatten()
        .map(|name| {
            json!({
                "name": name,
                "state": "uploaded",
                "browser_download_url": format!("{}/download/{tag}/{name}", self.github.uri()),
            })
        })
        .collect();
        json!({
            "tag_name": tag,
            "html_url": format!("https://example.com/{tag}"),
            "draft": false,
            "prerelease": tag.contains('-'),
            "assets": assets,
        })
    }

    async fn serve(&self, latest: ResponseTemplate, list: ResponseTemplate) {
        self.github.reset().await;
        for (at, response) in [("releases/latest", latest), ("releases", list)] {
            Mock::given(method("GET"))
                .and(path(format!("/repos/{DEFAULT_OWNER}/{DEFAULT_REPO}/{at}")))
                .respond_with(response)
                .mount(&self.github)
                .await;
        }
    }

    /// 正式版は v98.0.0、RC版は v99.0.0-rc.1 が最新の状態
    async fn serve_both(&self) {
        let stable = self.release_json("v98.0.0");
        let candidate = self.release_json("v99.0.0-rc.1");
        self.serve(ok(stable.clone()), ok(json!([candidate, stable])))
            .await;
    }

    async fn switch(&self, channel: UpdateChannel) -> Result<bool, LbError> {
        self.manager
            .switch_channel(&self.pool, ADMIN, channel)
            .await
    }

    async fn latest(&self) -> Option<String> {
        match self.manager.state().await {
            UpdateState::Available { latest, .. } => Some(latest),
            _ => None,
        }
    }

    fn cache(&self) -> String {
        fs::read_to_string(&self.manager.inner.cache_path).unwrap_or_default()
    }

    fn download_dir(&self, version: &str) -> std::path::PathBuf {
        self.manager.inner.updates_dir.join(version)
    }

    fn add_download(&self, version: &str) {
        fs::create_dir_all(self.download_dir(version)).unwrap();
        fs::write(self.download_dir(version).join("payload"), "x").unwrap();
    }

    fn schedule(&self, target: &str) {
        self.manager
            .create_schedule(schedule::UpdateSchedule {
                mode: schedule::ScheduleMode::Idle,
                scheduled_at: None,
                scheduled_by: "admin".into(),
                target_version: target.into(),
                created_at: Utc::now(),
            })
            .unwrap();
    }

    async fn stored(&self) -> Option<String> {
        SettingsStorage::new(self.pool.clone())
            .get_setting(KEY_UPDATE_CHANNEL)
            .await
            .unwrap()
    }
}

fn ok(body: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(body)
}

#[tokio::test]
async fn the_channel_decides_the_candidate() {
    let w = World::new().await;
    w.serve_both().await;
    assert_eq!(w.manager.channel(), Stable);
    w.manager.check_only(true).await.unwrap();
    assert_eq!(w.latest().await.as_deref(), Some("98.0.0"));

    w.switch(ReleaseCandidates).await.unwrap();
    assert_eq!(w.manager.channel(), ReleaseCandidates);
    // 切替前の候補を、確認が済むまで見せない
    assert_eq!(w.latest().await, None);
    w.manager.check_only(true).await.unwrap();
    assert_eq!(w.latest().await.as_deref(), Some("99.0.0-rc.1"));
}

#[tokio::test]
async fn stable_ignores_a_candidate_published_without_the_prerelease_mark() {
    let w = World::new().await;
    w.serve(
        ok(w.release_json("v99.0.0-rc.1")),
        ResponseTemplate::new(500),
    )
    .await;
    let state = w.manager.check_only(true).await.unwrap();
    assert!(matches!(state, UpdateState::UpToDate { .. }), "{state:?}");
}

#[tokio::test]
async fn drafts_marked_prereleases_and_unfinished_assets_are_not_candidates() {
    let w = World::new().await;
    let mut draft = w.release_json("v99.0.0-rc.5");
    draft["draft"] = json!(true);
    let mut marked = w.release_json("v99.0.0");
    marked["prerelease"] = json!(true);
    let mut uploading = w.release_json("v99.0.0-rc.4");
    for asset in uploading["assets"].as_array_mut().unwrap() {
        asset["state"] = json!("starter");
    }
    let mut other_platform = w.release_json("v99.0.0-rc.3");
    other_platform["assets"] = json!([{
        "name": "llmlb-plan9-mips.tar.gz", "state": "uploaded",
        "browser_download_url": "https://example.com/x",
    }]);
    let mut empty = w.release_json("v99.0.0-rc.2");
    empty["assets"] = json!([]);
    w.serve(
        ResponseTemplate::new(500),
        ok(json!([
            draft,
            marked,
            uploading,
            other_platform,
            empty,
            w.release_json("v99.0.0-rc.1")
        ])),
    )
    .await;
    w.switch(ReleaseCandidates).await.unwrap();
    w.manager.check_only(true).await.unwrap();
    assert_eq!(w.latest().await.as_deref(), Some("99.0.0-rc.1"));
}

#[tokio::test]
async fn a_failed_check_is_never_reported_as_up_to_date() {
    let w = World::new().await;
    w.serve(ResponseTemplate::new(500), ok(json!([]))).await;
    w.switch(ReleaseCandidates).await.unwrap();
    // 1回目は成功して「候補なし」を保存する
    w.manager.check_only(true).await.unwrap();
    w.serve(ResponseTemplate::new(500), ResponseTemplate::new(500))
        .await;
    assert!(w.manager.check_only(true).await.is_err());
}

/// 前に見つけた候補は残すが、確認できたとは答えない
#[tokio::test]
async fn a_failed_check_keeps_the_candidate_and_is_reported() {
    let w = World::new().await;
    w.serve_both().await;
    w.switch(ReleaseCandidates).await.unwrap();
    w.manager.check_only(true).await.unwrap();
    w.serve(ResponseTemplate::new(500), ResponseTemplate::new(500))
        .await;
    assert!(w.manager.check_only(true).await.is_err());
    assert_eq!(w.latest().await.as_deref(), Some("99.0.0-rc.1"));

    // 状態に候補がなく、保存済みの結果から戻した場合も同じ
    *w.manager.inner.state.write().await = UpdateState::UpToDate { checked_at: None };
    assert!(w.manager.check_only(true).await.is_err());
    assert_eq!(w.latest().await.as_deref(), Some("99.0.0-rc.1"));
}

/// 更新に失敗したときの調査先として案内しているため、配布物と一緒に消さない
#[tokio::test]
async fn returning_to_stable_keeps_the_helper_log() {
    let w = World::new().await;
    w.switch(ReleaseCandidates).await.unwrap();
    let dir = w.download_dir("99.0.0-rc.1");
    fs::create_dir_all(dir.join("extracted")).unwrap();
    fs::write(dir.join("extracted").join("llmlb"), "binary").unwrap();
    fs::write(dir.join("package.tar.gz"), "package").unwrap();
    fs::write(dir.join("helper.log"), "failed").unwrap();
    w.switch(Stable).await.unwrap();
    let left: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(left, ["helper.log"]);
}

#[tokio::test]
async fn a_failed_check_after_a_switch_is_shown() {
    let w = World::new().await;
    w.serve(ResponseTemplate::new(500), ResponseTemplate::new(500))
        .await;
    w.switch(ReleaseCandidates).await.unwrap();
    w.manager.check_after_switch().await;
    let state = w.manager.state().await;
    assert!(matches!(state, UpdateState::Failed { .. }), "{state:?}");
}

#[tokio::test]
async fn returning_to_stable_discards_the_candidate_and_its_download() {
    let mut w = World::new().await;
    w.serve_both().await;
    w.switch(ReleaseCandidates).await.unwrap();
    w.manager.check_only(true).await.unwrap();
    w.add_download("99.0.0-rc.1");
    w.add_download("98.0.0");

    w.switch(Stable).await.unwrap();
    assert_eq!(w.latest().await, None);
    assert!(!w.download_dir("99.0.0-rc.1").exists());
    assert!(w.download_dir("98.0.0").exists());
    assert!(!w.cache().contains("rc.1"), "{}", w.cache());
    assert!(!w.manager.cache_path(ReleaseCandidates).exists());

    w.restart().await;
    w.manager.check_and_maybe_download(false).await.unwrap();
    assert_eq!(w.manager.channel(), Stable);
    assert_eq!(w.latest().await.as_deref(), Some("98.0.0"));
}

#[tokio::test]
async fn a_restart_keeps_the_channel_but_not_results_from_the_other_one() {
    let mut w = World::new().await;
    w.serve_both().await;
    w.manager.check_only(true).await.unwrap();
    let from_stable = w.cache();
    w.switch(ReleaseCandidates).await.unwrap();
    // 切替の直後に止まり、前の結果が残った場合
    fs::write(&w.manager.inner.cache_path, from_stable).unwrap();
    w.restart().await;
    assert_eq!(w.manager.channel(), ReleaseCandidates);
    w.manager.check_and_maybe_download(false).await.unwrap();
    assert_eq!(w.latest().await.as_deref(), Some("99.0.0-rc.1"));

    let from_candidates = fs::read_to_string(w.manager.cache_path(ReleaseCandidates)).unwrap();
    w.switch(Stable).await.unwrap();
    fs::write(&w.manager.inner.cache_path, from_candidates).unwrap();
    w.add_download("99.0.0-rc.1");
    w.restart().await;
    assert!(!w.download_dir("99.0.0-rc.1").exists());
    w.manager.check_and_maybe_download(false).await.unwrap();
    assert_eq!(w.latest().await.as_deref(), Some("98.0.0"));
}

#[tokio::test]
async fn a_result_saved_before_channels_existed_counts_as_stable() {
    let w = World::new().await;
    w.serve(ResponseTemplate::new(500), ResponseTemplate::new(500))
        .await;
    fs::write(
        &w.manager.inner.cache_path,
        json!({"last_checked_at": Utc::now(), "latest_version": "98.0.0"}).to_string(),
    )
    .unwrap();
    w.manager.check_only(false).await.unwrap();
    assert_eq!(w.latest().await.as_deref(), Some("98.0.0"));
}

/// 要求が届いたことを知らせてから、遅れて応答する
///
/// 応答を受け取る前に切り替えられるようにするために使う。
struct Slow {
    response: ResponseTemplate,
    arrived: std::sync::Arc<tokio::sync::Notify>,
}

impl wiremock::Respond for Slow {
    fn respond(&self, _: &wiremock::Request) -> ResponseTemplate {
        self.arrived.notify_one();
        self.response.clone()
    }
}

async fn serve_slowly(
    github: &MockServer,
    path_regex: &str,
    response: ResponseTemplate,
) -> std::sync::Arc<tokio::sync::Notify> {
    let arrived = std::sync::Arc::new(tokio::sync::Notify::new());
    Mock::given(method("GET"))
        .and(wiremock::matchers::path_regex(path_regex))
        .respond_with(Slow {
            response,
            arrived: arrived.clone(),
        })
        .mount(github)
        .await;
    arrived
}

#[tokio::test]
async fn a_check_started_before_the_switch_is_not_adopted() {
    let w = World::new().await;
    w.switch(ReleaseCandidates).await.unwrap();
    let arrived = serve_slowly(
        &w.github,
        "/releases$",
        ok(json!([w.release_json("v99.0.0-rc.1")])).set_delay(Duration::from_millis(600)),
    )
    .await;
    let manager = w.manager.clone();
    let check = tokio::spawn(async move { manager.check_only(true).await });
    arrived.notified().await;
    w.switch(Stable).await.unwrap();

    let state = check.await.unwrap().unwrap();
    assert!(matches!(state, UpdateState::UpToDate { .. }), "{state:?}");
    assert_eq!(w.latest().await, None);
    assert!(!w.cache().contains("rc.1"), "{}", w.cache());
}

#[tokio::test]
async fn a_download_started_before_the_switch_is_dropped() {
    let w = World::new().await;
    w.serve_both().await;
    w.switch(ReleaseCandidates).await.unwrap();
    w.manager.check_only(true).await.unwrap();
    let arrived = serve_slowly(
        &w.github,
        "^/download/",
        ResponseTemplate::new(200)
            .set_body_bytes(vec![0; 1024])
            .set_delay(Duration::from_secs(30)),
    )
    .await;
    let manager = w.manager.clone();
    let download = tokio::spawn(async move { manager.ensure_payload_ready().await });
    arrived.notified().await;
    w.switch(Stable).await.unwrap();

    let result = tokio::time::timeout(Duration::from_secs(5), download)
        .await
        .expect("the download must stop at the switch")
        .unwrap();
    assert!(result.is_err());
    assert!(!w.download_dir("99.0.0-rc.1").exists());
    let state = w.manager.state().await;
    assert!(matches!(state, UpdateState::UpToDate { .. }), "{state:?}");
}

fn applying(latest: &str) -> UpdateState {
    UpdateState::Applying {
        latest: latest.into(),
        method: ApplyMethod::PortableReplace,
        phase: ApplyPhase::Starting,
        phase_message: "test".into(),
        started_at: Utc::now(),
        timeout_at: None,
    }
}

#[tokio::test]
async fn a_check_finishing_during_an_update_does_not_hide_it() {
    let w = World::new().await;
    w.switch(ReleaseCandidates).await.unwrap();
    let arrived = serve_slowly(
        &w.github,
        "/releases$",
        ok(json!([w.release_json("v99.0.0-rc.1")])).set_delay(Duration::from_millis(300)),
    )
    .await;
    let manager = w.manager.clone();
    let check = tokio::spawn(async move { manager.check_only(true).await });
    arrived.notified().await;
    *w.manager.inner.state.write().await = applying("99.0.0-rc.1");
    check.await.unwrap().unwrap();

    let state = w.manager.state().await;
    assert!(matches!(state, UpdateState::Applying { .. }), "{state:?}");
    assert!(matches!(w.switch(Stable).await, Err(LbError::Conflict(_))));
}

#[tokio::test]
async fn a_stored_candidate_outside_the_channel_is_not_restored() {
    let w = World::new().await;
    w.serve(ResponseTemplate::new(500), ResponseTemplate::new(500))
        .await;
    fs::write(
        &w.manager.inner.cache_path,
        json!({"last_checked_at": Utc::now(), "latest_version": "99.0.0-rc.1"}).to_string(),
    )
    .unwrap();
    assert!(w.manager.check_only(false).await.is_err());
    assert_eq!(w.latest().await, None);
}

#[tokio::test]
async fn a_stable_release_beyond_the_list_is_still_a_candidate() {
    let w = World::new().await;
    let without_assets: Vec<_> = (1..=100)
        .map(|n| {
            let mut candidate = w.release_json(&format!("v99.0.0-rc.{n}"));
            candidate["assets"] = json!([]);
            candidate
        })
        .collect();
    w.serve(
        ok(w.release_json("v98.0.0")),
        ok(Value::Array(without_assets)),
    )
    .await;
    w.switch(ReleaseCandidates).await.unwrap();
    w.manager.check_only(true).await.unwrap();
    assert_eq!(w.latest().await.as_deref(), Some("98.0.0"));
}

#[tokio::test]
async fn candidates_are_offered_even_if_no_stable_release_exists() {
    let w = World::new().await;
    let candidates: Vec<_> = (1..=100)
        .map(|n| w.release_json(&format!("v99.0.0-rc.{n}")))
        .collect();
    w.serve(
        ResponseTemplate::new(404),
        ok(Value::Array(candidates.clone())),
    )
    .await;
    w.switch(ReleaseCandidates).await.unwrap();
    w.manager.check_only(true).await.unwrap();
    assert_eq!(w.latest().await.as_deref(), Some("99.0.0-rc.100"));

    // 正式版の有無が分からないときは、候補なしや古い候補を示さず、失敗とする
    w.serve(ResponseTemplate::new(500), ok(Value::Array(candidates)))
        .await;
    w.switch(Stable).await.unwrap();
    w.switch(ReleaseCandidates).await.unwrap();
    assert!(w.manager.check_only(true).await.is_err());
}

#[tokio::test]
async fn an_unreadable_stored_version_is_checked_again() {
    let w = World::new().await;
    w.serve_both().await;
    fs::write(
        &w.manager.inner.cache_path,
        json!({"last_checked_at": Utc::now(), "latest_version": "not-semver"}).to_string(),
    )
    .unwrap();
    w.manager.check_only(false).await.unwrap();
    assert_eq!(w.latest().await.as_deref(), Some("98.0.0"));
}

/// 切戻した旧版は `update-check.json` だけを読み、RC版の確認も尋ねない
#[tokio::test]
async fn a_candidate_is_not_left_where_an_older_program_reads_it() {
    let mut w = World::new().await;
    w.serve_both().await;
    w.switch(ReleaseCandidates).await.unwrap();
    w.manager.check_only(true).await.unwrap();
    assert!(!w.cache().contains("rc.1"), "{}", w.cache());

    // この版は、再起動後も取り直さずに使う
    w.serve(ResponseTemplate::new(500), ResponseTemplate::new(500))
        .await;
    w.restart().await;
    w.manager.check_only(false).await.unwrap();
    assert_eq!(w.latest().await.as_deref(), Some("99.0.0-rc.1"));
}

#[tokio::test]
async fn a_failed_download_removal_keeps_the_channel() {
    let w = World::new().await;
    w.switch(ReleaseCandidates).await.unwrap();
    let before = w.manager.selection();
    let blocked = w.download_dir("99.0.0-rc.1");
    fs::create_dir_all(blocked.parent().unwrap()).unwrap();
    fs::write(&blocked, "not a directory").unwrap();

    assert!(w.switch(Stable).await.is_err());
    assert_eq!(w.manager.selection(), before);
    assert_eq!(w.stored().await.as_deref(), Some("release_candidates"));
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM management_events")
        .fetch_one(&w.pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[tokio::test]
async fn a_deleted_payload_is_not_ready_if_saving_the_switch_fails() {
    let w = World::new().await;
    w.serve_both().await;
    w.switch(ReleaseCandidates).await.unwrap();
    w.manager.check_only(true).await.unwrap();
    let version = "99.0.0-rc.1";
    w.add_download(version);
    let binary_path = w.download_dir(version).join("payload");
    if let UpdateState::Available { payload, .. } = &mut *w.manager.inner.state.write().await {
        *payload = PayloadState::Ready {
            kind: PayloadKind::Portable {
                binary_path: binary_path.display().to_string(),
            },
        };
    }
    sqlx::query("DROP TABLE management_events")
        .execute(&w.pool)
        .await
        .unwrap();

    assert!(w.switch(Stable).await.is_err());
    assert_eq!(w.manager.channel(), ReleaseCandidates);
    assert!(!binary_path.exists());
    assert!(matches!(
        w.manager.state().await,
        UpdateState::Available {
            payload: PayloadState::NotReady,
            ..
        }
    ));
}

#[tokio::test]
async fn a_late_download_cannot_register_a_payload_deleted_by_a_failed_switch() {
    let w = World::new().await;
    w.serve_both().await;
    w.switch(ReleaseCandidates).await.unwrap();
    w.manager.check_only(true).await.unwrap();
    let selection = w.manager.selection();
    let version = "99.0.0-rc.1";
    w.add_download(version);
    let binary = w.download_dir(version).join("payload");
    let kind = PayloadKind::Portable {
        binary_path: binary.display().to_string(),
    };
    if let UpdateState::Available { payload, .. } = &mut *w.manager.inner.state.write().await {
        *payload = PayloadState::Downloading {
            started_at: Utc::now(),
            downloaded_bytes: None,
            total_bytes: None,
        };
    }
    sqlx::query("DROP TABLE management_events")
        .execute(&w.pool)
        .await
        .unwrap();
    assert!(w.switch(Stable).await.is_err());
    assert_eq!(w.manager.selection(), selection);
    assert!(!binary.exists());

    // 展開直後に切替が割り込み、完了登録だけが切替失敗後に行われる。
    assert!(w
        .manager
        .register_payload(selection, version, kind.clone())
        .await
        .is_err());
    assert!(matches!(
        w.manager.state().await,
        UpdateState::Available {
            payload: PayloadState::NotReady,
            ..
        }
    ));
    w.add_download(version);
    w.manager
        .register_payload(selection, version, kind)
        .await
        .unwrap();
}

#[tokio::test]
async fn the_channel_stays_if_the_previous_result_cannot_be_removed() {
    let w = World::new().await;
    // フォルダーは、ファイルとして削除できない
    fs::create_dir_all(&w.manager.inner.cache_path).unwrap();
    assert!(w.switch(ReleaseCandidates).await.is_err());
    assert_eq!(w.manager.channel(), Stable);
    assert_eq!(w.stored().await, None);
}

#[tokio::test]
async fn an_old_failure_does_not_reopen_the_gate() {
    let w = World::new().await;
    let before = w.manager.approval(ApplyRequestMode::Normal, None);
    w.switch(ReleaseCandidates).await.unwrap();
    w.manager.inner.gate.start_rejecting();
    let error = anyhow::anyhow!("old");
    w.manager.record_request_failure(&before, &error).await;
    assert!(w.manager.inner.gate.is_rejecting());
}

/// 切替の前に始めた処理は、控えた時点の値を渡す。元のチャンネルへ戻した後も一致しない
#[tokio::test]
async fn nothing_started_before_the_switch_touches_the_new_candidate() {
    let w = World::new().await;
    let before = w.manager.selection();
    w.switch(ReleaseCandidates).await.unwrap();
    w.switch(Stable).await.unwrap();
    assert_eq!(w.manager.channel(), before.channel);
    let kind = PayloadKind::Portable {
        binary_path: "new".into(),
    };
    *w.manager.inner.state.write().await =
        available_state_with_payload(PayloadState::Ready { kind });

    for mode in [
        ApplyRequestMode::Normal,
        ApplyRequestMode::InteractiveNormal,
        ApplyRequestMode::Force,
    ] {
        let mut request = ApplyRequest {
            mode,
            selection: before,
            version: Some("4.5.1".into()),
            schedule: None,
            started: false,
        };
        let error = w.manager.apply_flow(&mut request).await.unwrap_err();
        w.manager.record_request_failure(&request, &error).await;
    }
    assert!(!w.manager.inner.gate.is_rejecting());
    w.manager
        .set_payload_error(before, "4.5.1", "old".into())
        .await;
    let state = w.manager.state().await;
    assert!(
        matches!(
            state,
            UpdateState::Available {
                payload: PayloadState::Ready { .. },
                ..
            }
        ),
        "{state:?}"
    );
    assert!(w.manager.get_history().is_empty());

    *w.manager.inner.state.write().await = UpdateState::UpToDate { checked_at: None };
    w.manager.record_check_failure(before, "old".into()).await;
    let state = w.manager.state().await;
    assert!(matches!(state, UpdateState::UpToDate { .. }), "{state:?}");
}

#[tokio::test]
async fn a_scheduled_candidate_blocks_the_return_to_stable() {
    let w = World::new().await;
    w.switch(ReleaseCandidates).await.unwrap();
    w.schedule("99.0.0-rc.1");
    let error = w.switch(Stable).await.unwrap_err();
    assert!(matches!(error, LbError::Conflict(_)), "{error:?}");
    assert_eq!(w.manager.channel(), ReleaseCandidates);
    assert_eq!(w.stored().await.as_deref(), Some("release_candidates"));
    assert!(w.manager.get_schedule().unwrap().is_some());

    w.manager.cancel_schedule().await.unwrap();
    w.schedule("98.0.0");
    w.switch(Stable).await.unwrap();
    assert!(w.manager.get_schedule().unwrap().is_some());
}

#[tokio::test]
async fn an_update_in_progress_blocks_the_switch() {
    let w = World::new().await;
    *w.manager.inner.state.write().await = UpdateState::Draining {
        latest: "98.0.0".into(),
        in_flight: 1,
        requested_at: Utc::now(),
        timeout_at: Utc::now(),
    };
    let error = w.switch(ReleaseCandidates).await.unwrap_err();
    assert!(matches!(error, LbError::Conflict(_)), "{error:?}");
    assert_eq!(w.stored().await, None);
}

#[tokio::test]
async fn an_apply_approved_for_the_old_candidate_is_forgotten() {
    let w = World::new().await;
    w.manager.request_apply(ApplyRequestMode::Normal, None);
    w.switch(ReleaseCandidates).await.unwrap();
    assert_eq!(w.manager.take_apply_request(), None);
}

/// 同じ版の承認は優先するほうを、違う版の承認は新しいほうを残す
#[tokio::test]
async fn a_newer_approval_replaces_the_waiting_one() {
    let w = World::new().await;
    let (first, second) = (Some("98.0.0".to_string()), Some("98.0.1".to_string()));
    w.manager
        .request_apply(ApplyRequestMode::Force, first.clone());
    w.manager.request_apply(ApplyRequestMode::Normal, first);
    assert_eq!(pending_mode(&w.manager), Some(ApplyRequestMode::Force));

    w.manager.request_apply(ApplyRequestMode::Force, None);
    w.manager
        .request_apply(ApplyRequestMode::Normal, second.clone());
    assert_eq!(
        w.manager.take_apply_request(),
        Some(w.manager.approval(ApplyRequestMode::Normal, second))
    );
}

#[tokio::test]
async fn the_switch_and_its_audit_record_are_saved_together() {
    let w = World::new().await;
    assert!(w.switch(ReleaseCandidates).await.unwrap());
    // 同じ値の保存では、記録を増やさない
    assert!(!w.switch(ReleaseCandidates).await.unwrap());
    let rows: Vec<(String, String, String, Option<String>, String)> = sqlx::query_as(
        "SELECT actor_id, target_type, target_id, before_json, after_json FROM management_events",
    )
    .fetch_all(&w.pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 1);
    let (actor, kind, target, before, after) = &rows[0];
    assert_eq!(
        (actor.as_str(), kind.as_str(), target.as_str()),
        (ADMIN, "setting", KEY_UPDATE_CHANNEL)
    );
    let json = |text: &str| serde_json::from_str::<Value>(text).unwrap();
    assert_eq!(json(before.as_deref().unwrap()), json!({"value": "stable"}));
    assert_eq!(json(after), json!({"value": "release_candidates"}));

    sqlx::query("DROP TABLE management_events")
        .execute(&w.pool)
        .await
        .unwrap();
    assert!(w.switch(Stable).await.is_err());
    assert_eq!(w.manager.channel(), ReleaseCandidates);
    assert_eq!(w.stored().await.as_deref(), Some("release_candidates"));
}

#[test]
fn the_label_names_a_release_candidate() {
    assert_eq!(version_label("6.8.0"), "v6.8.0");
    assert_eq!(
        version_label("6.8.0-rc.3"),
        "v6.8.0-rc.3 (Release candidate)"
    );
}

#[test]
fn only_a_release_candidate_needs_confirmation() {
    assert_eq!(candidate_confirmation("6.8.0"), None);
    let text = candidate_confirmation("6.8.0-rc.3").unwrap();
    assert!(text.contains("Install release candidate v6.8.0-rc.3?"));
    assert!(text.contains("Rollback restores the program only, not the database."));
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
#[tokio::test]
async fn the_tray_follows_the_same_candidate_and_release_page() {
    #[derive(Default)]
    struct Tray(std::sync::Mutex<Vec<String>>);
    impl UpdateNotifier for Tray {
        fn notify_update_available(&self, latest: String, release_url: String) {
            self.0
                .lock()
                .unwrap()
                .push(format!("{latest} {release_url}"));
        }
        fn notify_update_ready(&self) {}
        fn notify_update_failed(&self, _: String) {}
        fn notify_update_up_to_date(&self) {
            self.0.lock().unwrap().push("none".into());
        }
        fn notify_schedule(&self, _: Option<schedule::UpdateSchedule>) {}
    }
    let w = World::new().await;
    w.serve_both().await;
    let tray = std::sync::Arc::new(Tray::default());
    w.manager.set_tray_proxy(tray.clone()).await;
    w.switch(ReleaseCandidates).await.unwrap();
    w.manager.check_only(true).await.unwrap();
    w.switch(Stable).await.unwrap();
    assert_eq!(
        *tray.0.lock().unwrap(),
        [
            "none",
            "99.0.0-rc.1 https://example.com/v99.0.0-rc.1",
            "none"
        ]
    );
}
