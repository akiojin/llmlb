//! GitHub Releases API からの最新リリース取得とタグ→バージョン変換
//!
//! arch-review \[H2\]: update/mod.rs が純ドメイン・IO・OS プロセス・UI を 1 ファイルに
//! 混載していたため、GitHub Releases API の呼び出しとレスポンス型を submodule へ
//! 切り出した。UpdateManager 本体からは `pub(super)` 経由で従来どおり呼び出す。

use anyhow::{anyhow, Context, Result};
use semver::Version;
use serde::Deserialize;
use std::time::Duration;

#[derive(Debug, Clone, Deserialize)]
struct GitHubReleaseResponse {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    assets: Vec<GitHubAssetResponse>,
}

#[derive(Debug, Clone, Deserialize)]
struct GitHubAssetResponse {
    name: String,
    browser_download_url: String,
    /// 公開の途中の配布物は `uploaded` 以外になる
    state: Option<String>,
}

impl GitHubReleaseResponse {
    /// 下書きと、正式版の版数のまま事前公開とされた版
    fn is_withheld(&self) -> bool {
        self.draft
            || (self.prerelease
                && parse_tag_to_version(&self.tag_name).is_ok_and(|v| v.pre.is_empty()))
    }
}

impl From<GitHubReleaseResponse> for GitHubRelease {
    fn from(response: GitHubReleaseResponse) -> Self {
        Self {
            tag_name: response.tag_name,
            html_url: response.html_url,
            assets: response
                .assets
                .into_iter()
                .filter(|asset| asset.state.as_deref().is_none_or(|s| s == "uploaded"))
                .map(|asset| GitHubAsset {
                    name: asset.name,
                    browser_download_url: asset.browser_download_url,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct GitHubAsset {
    pub(super) name: String,
    pub(super) browser_download_url: String,
}

#[derive(Debug, Clone)]
pub(super) struct GitHubRelease {
    pub(super) tag_name: String,
    pub(super) html_url: String,
    pub(super) assets: Vec<GitHubAsset>,
}

/// リリースの取得先
pub(super) struct ReleaseSource<'a> {
    pub(super) client: &'a reqwest::Client,
    pub(super) owner: &'a str,
    pub(super) repo: &'a str,
    pub(super) api_base_url: Option<&'a str>,
    pub(super) timeout: Duration,
}

impl ReleaseSource<'_> {
    /// GitHub が最新とする正式版
    pub(super) async fn latest(&self) -> Result<GitHubRelease> {
        let release: GitHubReleaseResponse = self.get("releases/latest").await?;
        Ok(release.into())
    }

    /// 事前公開版を含む直近の100件。それより前もある場合は、最新の正式版があれば加える
    pub(super) async fn recent(&self) -> Result<Vec<GitHubRelease>> {
        let mut releases: Vec<GitHubReleaseResponse> = self.get("releases?per_page=100").await?;
        if releases.len() == 100 {
            releases.extend(self.find("releases/latest").await?);
        }
        Ok(releases
            .into_iter()
            .filter(|release| !release.is_withheld())
            .map(GitHubRelease::from)
            .collect())
    }

    async fn get<T: serde::de::DeserializeOwned>(&self, resource: &str) -> Result<T> {
        self.find(resource)
            .await?
            .ok_or_else(|| anyhow!("GitHub API returned 404"))
    }

    /// 存在しなければ `None`
    async fn find<T: serde::de::DeserializeOwned>(&self, resource: &str) -> Result<Option<T>> {
        let base = self.api_base_url.unwrap_or("https://api.github.com");
        let url = format!("{base}/repos/{}/{}/{resource}", self.owner, self.repo);
        let res = self
            .client
            .get(url)
            .header("accept", "application/vnd.github+json")
            .header("user-agent", format!("llmlb/{}", env!("CARGO_PKG_VERSION")))
            .timeout(self.timeout)
            .send()
            .await
            .context("Failed to call GitHub Releases API")?;
        if res.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !res.status().is_success() {
            return Err(anyhow!("GitHub API returned {}", res.status().as_u16()));
        }
        res.json()
            .await
            .map(Some)
            .context("Failed to parse GitHub release JSON")
    }
}

pub(super) fn parse_tag_to_version(tag: &str) -> Result<Version> {
    let normalized = tag.strip_prefix('v').unwrap_or(tag);
    Version::parse(normalized).map_err(|e| anyhow!("Invalid tag semver: {e}"))
}
