use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use once_cell::sync::Lazy;
use regex::Regex;
use rusqlite::Connection;
use tauri::AppHandle;

use crate::agents::AgentDef;
use crate::db::{self, PackSource};
use crate::error::{AppError, AppResult};
use crate::install::{
    effective_root, extract_zip_filtered, find_first_skill_md, unique_staging_dir,
};
use crate::models::{
    AppUpdateAsset, AppUpdateInfo, AutoUpdateResult, SkillBackup, SkillUpdateInfo,
    SkillUpdateResult, SourceProbeResult,
};
use crate::paths::{is_under, Workspace};
use crate::state::AppStateInner;

pub const MAX_APP_ASSET_BYTES: u64 = 300 * 1024 * 1024;
pub(crate) const MAX_SKILL_ZIP_BYTES: u64 = 150 * 1024 * 1024;
const MAX_SKILL_EXTRACT_BYTES: u64 = 250 * 1024 * 1024;
const MAX_SKILL_EXTRACT_FILES: usize = 30_000;

fn user_agent() -> String {
    format!("SkillManager/{}", env!("CARGO_PKG_VERSION"))
}

fn normalize_proxy(raw: &str) -> Option<String> {
    let mut value = raw.trim().trim_matches('"').to_string();
    if value.is_empty() {
        return None;
    }
    if !value.contains("://") {
        value = format!("http://{value}");
    }
    let lower = value.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        Some(value)
    } else {
        None
    }
}

fn proxy_from_env() -> Option<String> {
    for key in [
        "HTTPS_PROXY",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
        "HTTP_PROXY",
        "http_proxy",
    ] {
        if let Ok(value) = std::env::var(key) {
            if let Some(proxy) = normalize_proxy(&value) {
                return Some(proxy);
            }
        }
    }
    None
}

fn parse_proxy_server(server: &str) -> Option<String> {
    let trimmed = server.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains('=') {
        let pairs: Vec<(&str, &str)> = trimmed
            .split(';')
            .filter_map(|part| part.split_once('='))
            .collect();
        for key in ["https", "http", "socks"] {
            if let Some((_, value)) = pairs
                .iter()
                .find(|(name, _)| name.trim().eq_ignore_ascii_case(key))
            {
                return normalize_proxy(value);
            }
        }
        return None;
    }
    normalize_proxy(trimmed)
}

#[cfg(windows)]
fn windows_system_proxy() -> Option<String> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_DWORD,
        REG_SZ,
    };
    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }
    let key_path = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings");
    let mut key: HKEY = std::ptr::null_mut();
    let mut server = String::new();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, key_path.as_ptr(), 0, KEY_READ, &mut key) != 0 {
            return None;
        }
        let mut enabled: u32 = 0;
        let mut value_type: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        let enable_name = wide("ProxyEnable");
        let ok = RegQueryValueExW(
            key,
            enable_name.as_ptr(),
            std::ptr::null(),
            &mut value_type,
            (&mut enabled as *mut u32).cast::<u8>(),
            &mut size,
        );
        if ok != 0 || value_type != REG_DWORD || enabled == 0 {
            RegCloseKey(key);
            return None;
        }
        let server_name = wide("ProxyServer");
        let mut size = 0u32;
        if RegQueryValueExW(
            key,
            server_name.as_ptr(),
            std::ptr::null(),
            &mut value_type,
            std::ptr::null_mut(),
            &mut size,
        ) == 0
            && size > 0
        {
            let mut buffer = vec![0u16; (size as usize) / 2 + 2];
            let mut buffer_size = (buffer.len() * 2) as u32;
            if RegQueryValueExW(
                key,
                server_name.as_ptr(),
                std::ptr::null(),
                &mut value_type,
                buffer.as_mut_ptr().cast::<u8>(),
                &mut buffer_size,
            ) == 0
                && value_type == REG_SZ
            {
                let length = buffer
                    .iter()
                    .position(|&ch| ch == 0)
                    .unwrap_or(buffer.len());
                server = String::from_utf16_lossy(&buffer[..length]);
            }
        }
        RegCloseKey(key);
    }
    parse_proxy_server(&server)
}

#[cfg(not(windows))]
fn windows_system_proxy() -> Option<String> {
    None
}

fn system_proxy_url() -> Option<String> {
    proxy_from_env().or_else(windows_system_proxy)
}

pub(crate) fn http_agent(connect_secs: u64, read_secs: u64) -> ureq::Agent {
    let mut builder = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(connect_secs))
        .timeout_read(Duration::from_secs(read_secs))
        .user_agent(&user_agent());
    if let Some(url) = system_proxy_url() {
        if let Ok(proxy) = ureq::Proxy::new(&url) {
            builder = builder.proxy(proxy);
        }
    }
    builder.build()
}

fn now_string() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

pub(crate) fn encode_segment(value: &str) -> String {
    let mut out = String::new();
    for byte in value.as_bytes() {
        let ch = *byte as char;
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '~') {
            out.push(ch);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn truncate_text(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max).collect();
        out.push('…');
        out
    }
}

// ---------------------------------------------------------------------------
// Version helpers
// ---------------------------------------------------------------------------

pub fn parse_semver(raw: &str) -> (u64, u64, u64) {
    let cleaned = raw.trim().trim_start_matches(['v', 'V']);
    let core = cleaned.split(['-', '+']).next().unwrap_or(cleaned);
    let mut parts = core.split('.');
    let major = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    (major, minor, patch)
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    parse_semver(latest) > parse_semver(current)
}

fn asset_score(name: &str) -> u8 {
    let lower = name.to_lowercase();
    if lower.ends_with(".exe") && lower.contains("setup") {
        3
    } else if lower.ends_with(".exe") {
        2
    } else if lower.ends_with(".zip") {
        1
    } else {
        0
    }
}

pub fn select_best_installer_asset(assets: &[AppUpdateAsset]) -> Option<AppUpdateAsset> {
    assets
        .iter()
        .filter(|asset| asset_score(&asset.name) >= 2)
        .max_by_key(|asset| asset_score(&asset.name))
        .cloned()
}

// ---------------------------------------------------------------------------
// Skill updates (source repositories)
// ---------------------------------------------------------------------------

static ATOM_SHA_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(?:Grit::Commit/|/commit/)([0-9a-f]{40})").expect("atom sha regex")
});
static LOCAL_SHA_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"@([0-9a-fA-F]{6,40})").expect("local sha regex"));

pub fn parse_atom_head_sha(body: &str) -> Option<String> {
    ATOM_SHA_RE
        .captures(body)
        .map(|caps| caps[1].to_lowercase())
}

pub(crate) fn fetch_remote_head(
    owner: &str,
    repo: &str,
    branch: &str,
) -> Result<(String, String), String> {
    let candidates: Vec<String> = if branch.trim().is_empty() || branch.eq_ignore_ascii_case("HEAD")
    {
        vec!["main".to_string(), "master".to_string()]
    } else {
        vec![branch.trim().to_string()]
    };
    let agent = http_agent(8, 12);
    let mut last_error = String::new();
    for candidate in candidates {
        let url = format!(
            "https://github.com/{}/{}/commits/{}.atom",
            encode_segment(owner),
            encode_segment(repo),
            encode_segment(&candidate)
        );
        match agent.get(&url).call() {
            Ok(response) => match response.into_string() {
                Ok(body) => match parse_atom_head_sha(&body) {
                    Some(sha) => return Ok((sha, candidate)),
                    None => {
                        last_error = format!("提交订阅中未解析到 commit SHA（分支 {candidate}）")
                    }
                },
                Err(err) => last_error = format!("读取远端响应失败：{err}"),
            },
            Err(ureq::Error::Status(code, _)) => {
                last_error = format!("GitHub 返回 HTTP {code}（分支 {candidate}）");
            }
            Err(ureq::Error::Transport(transport)) => {
                last_error = format!("网络不可达：{transport}");
                break;
            }
        }
    }
    Err(if last_error.is_empty() {
        "无法访问 GitHub".to_string()
    } else {
        last_error
    })
}

#[derive(Debug, Clone)]
pub(crate) struct GitHubRepoInfo {
    pub description: String,
    pub license: String,
    pub default_branch: String,
}

pub(crate) fn fetch_github_repo_info(owner: &str, repo: &str) -> AppResult<GitHubRepoInfo> {
    let url = format!(
        "https://api.github.com/repos/{}/{}",
        encode_segment(owner),
        encode_segment(repo)
    );
    let agent = http_agent(8, 12);
    let response = agent
        .get(&url)
        .set("Accept", "application/vnd.github+json")
        .set("X-GitHub-Api-Version", "2022-11-28")
        .call();
    let value: serde_json::Value = match response {
        Ok(resp) => resp
            .into_json::<serde_json::Value>()
            .map_err(|err| AppError::io(format!("解析 GitHub 仓库信息失败：{err}")))?,
        Err(ureq::Error::Status(404, _)) => {
            return Err(AppError::not_found("GitHub 仓库不存在或为私有仓库"));
        }
        Err(ureq::Error::Status(403 | 429, _)) => {
            if let Ok(info) = fetch_github_repo_info_html(owner, repo) {
                return Ok(info);
            }
            return Err(AppError::io(
                "GitHub API 限流或拒绝访问（未登录约每小时 60 次），请稍后再试",
            ));
        }
        Err(ureq::Error::Status(code, _)) => {
            return Err(AppError::io(format!("GitHub 返回 HTTP {code}")));
        }
        Err(ureq::Error::Transport(transport)) => {
            return Err(AppError::io(format!("网络不可达：{transport}")));
        }
    };
    let description = value
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .chars()
        .take(2000)
        .collect::<String>();
    let license = value
        .get("license")
        .and_then(|license| {
            license
                .get("spdx_id")
                .and_then(|v| v.as_str())
                .or_else(|| license.get("name").and_then(|v| v.as_str()))
        })
        .unwrap_or("")
        .trim()
        .to_string();
    let default_branch = value
        .get("default_branch")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    Ok(GitHubRepoInfo {
        description,
        license,
        default_branch,
    })
}

fn html_between<'a>(body: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let from = body.find(start)? + start.len();
    let rest = &body[from..];
    let to = rest.find(end)?;
    Some(&rest[..to])
}

fn decode_html_entities(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

fn parse_github_repo_html(body: &str, owner: &str, repo: &str) -> Option<GitHubRepoInfo> {
    let raw_description = html_between(body, "<meta name=\"description\" content=\"", "\"")
        .or_else(|| html_between(body, "<meta property=\"og:description\" content=\"", "\""));
    let mut description = raw_description
        .map(|value| decode_html_entities(value.trim()))
        .unwrap_or_default();
    let suffix = format!(" - {owner}/{repo}");
    if let Some(stripped) = description.strip_suffix(&suffix) {
        description = stripped.trim().to_string();
    }
    let description = description.chars().take(2000).collect::<String>();
    let default_branch = html_between(body, "\"defaultBranch\":\"", "\"")
        .map(|value| decode_html_entities(value.trim()))
        .unwrap_or_default();
    let license = html_between(body, "\"license\":{\"spdxId\":\"", "\"")
        .map(|value| decode_html_entities(value.trim()))
        .unwrap_or_default();
    let license = if license.eq_ignore_ascii_case("NOASSERTION") {
        String::new()
    } else {
        license
    };
    if description.is_empty() && default_branch.is_empty() && license.is_empty() {
        return None;
    }
    Some(GitHubRepoInfo {
        description,
        license,
        default_branch,
    })
}

fn fetch_github_repo_info_html(owner: &str, repo: &str) -> AppResult<GitHubRepoInfo> {
    let url = format!(
        "https://github.com/{}/{}",
        encode_segment(owner),
        encode_segment(repo)
    );
    let response = http_agent(8, 12)
        .get(&url)
        .set("Accept", "text/html,application/xhtml+xml")
        .call()
        .map_err(|err| AppError::io(format!("读取 GitHub 仓库页面失败：{err}")))?;
    let mut buf = Vec::new();
    response
        .into_reader()
        .take(2 * 1024 * 1024)
        .read_to_end(&mut buf)
        .map_err(|err| AppError::io(format!("读取 GitHub 仓库页面失败：{err}")))?;
    let body = String::from_utf8_lossy(&buf);
    parse_github_repo_html(&body, owner, repo)
        .ok_or_else(|| AppError::io("GitHub 仓库页面中没有可解析的元数据"))
}

pub fn probe_source_metadata(
    url: &str,
    branch_hint: Option<&str>,
    subpath_hint: Option<&str>,
) -> AppResult<SourceProbeResult> {
    let gh = crate::sources::parse_github_url(url)?;
    let info = fetch_github_repo_info(&gh.owner, &gh.repo)?;
    let branch_hint = branch_hint.map(str::trim).unwrap_or("");
    let subpath_hint = subpath_hint.unwrap_or("");
    let (branch, subpath) = if !gh.branch.is_empty() {
        crate::sources::normalize_branch_subpath(&gh.branch, &gh.subpath)?
    } else {
        let branch = if branch_hint.is_empty() {
            info.default_branch.as_str()
        } else {
            branch_hint
        };
        crate::sources::normalize_branch_subpath(branch, subpath_hint)?
    };
    let license = if info.license.eq_ignore_ascii_case("NOASSERTION") {
        String::new()
    } else {
        info.license
    };
    Ok(SourceProbeResult {
        repo: format!("{}/{}", gh.owner, gh.repo),
        url: gh.url,
        owner: gh.owner,
        repo_slug: gh.repo,
        branch,
        subpath,
        description: info.description,
        license,
        message: if info.default_branch.is_empty() {
            "已从 GitHub 获取仓库元数据".to_string()
        } else {
            format!(
                "已从 GitHub 获取仓库元数据（默认分支 {}）",
                info.default_branch
            )
        },
    })
}

pub fn evaluate_skill_update(
    source: &PackSource,
    stored_sha: Option<&str>,
    fetched: Result<(String, String), String>,
    checked_at: &str,
) -> SkillUpdateInfo {
    let base = SkillUpdateInfo {
        slug: source.slug.clone(),
        status: "error".into(),
        local_version: source.version.clone(),
        remote_sha: stored_sha.unwrap_or("").to_string(),
        remote_ref: String::new(),
        checked_at: checked_at.to_string(),
        message: String::new(),
        official_url: source.url.clone(),
    };
    if source.owner.is_empty() || source.repo_slug.is_empty() {
        return SkillUpdateInfo {
            status: "not_configured".into(),
            message: "该技能没有登记官方来源仓库".into(),
            ..base
        };
    }
    let (remote_sha, remote_ref) = match fetched {
        Ok(value) => value,
        Err(err) => {
            return SkillUpdateInfo {
                message: err,
                ..base
            }
        }
    };
    let short = &remote_sha[..remote_sha.len().min(7)];
    let local_sha = LOCAL_SHA_RE
        .captures(&source.version)
        .map(|caps| caps[1].to_lowercase());
    if let Some(local) = &local_sha {
        if remote_sha.starts_with(local.as_str()) {
            return SkillUpdateInfo {
                status: "up_to_date".into(),
                remote_sha,
                remote_ref,
                message: "本地版本与远端最新提交一致".into(),
                ..base
            };
        }
    }
    if let Some(stored) = stored_sha.filter(|s| !s.is_empty()) {
        if stored.eq_ignore_ascii_case(&remote_sha) {
            return SkillUpdateInfo {
                status: "up_to_date".into(),
                remote_sha,
                remote_ref,
                message: "与上次记录的远端版本一致".into(),
                ..base
            };
        }
        return SkillUpdateInfo {
            status: "update_available".into(),
            remote_ref,
            message: format!(
                "发现新提交 {short}（上次记录 {}）",
                &stored[..stored.len().min(7)]
            ),
            remote_sha,
            ..base
        };
    }
    SkillUpdateInfo {
        status: "baseline".into(),
        remote_ref,
        message: format!("已记录远端最新提交 {short}；再次检查即可判断是否有更新"),
        remote_sha,
        ..base
    }
}

pub fn check_skill_update_remote(source: &PackSource, stored_sha: Option<&str>) -> SkillUpdateInfo {
    let checked_at = now_string();
    if source.owner.is_empty() || source.repo_slug.is_empty() {
        return evaluate_skill_update(source, stored_sha, Err(String::new()), &checked_at);
    }
    let fetched = fetch_remote_head(&source.owner, &source.repo_slug, &source.branch);
    evaluate_skill_update(source, stored_sha, fetched, &checked_at)
}

pub(crate) fn download_url_to_file(
    url: &str,
    dest: &Path,
    max_bytes: u64,
    connect_secs: u64,
    read_secs: u64,
) -> AppResult<u64> {
    download_url_to_file_with(url, dest, max_bytes, connect_secs, read_secs, |_, _| true)
}

/// Streams `url` into `dest`. `on_progress(downloaded, content_length)` runs after every
/// chunk; returning `false` aborts the transfer (cancellation) and removes the `.part` file.
pub(crate) fn download_url_to_file_with(
    url: &str,
    dest: &Path,
    max_bytes: u64,
    connect_secs: u64,
    read_secs: u64,
    on_progress: impl FnMut(u64, Option<u64>) -> bool,
) -> AppResult<u64> {
    let agent = http_agent(connect_secs, read_secs);
    let response = agent.get(url).call().map_err(|err| match err {
        ureq::Error::Status(code, _) => AppError::io(format!("下载失败：远端返回 HTTP {code}")),
        ureq::Error::Transport(transport) => {
            AppError::io(format!("下载失败：网络不可达（{transport}）"))
        }
    })?;
    let total_size: Option<u64> = response
        .header("Content-Length")
        .and_then(|value| value.trim().parse::<u64>().ok());
    stream_to_file(
        response.into_reader(),
        dest,
        max_bytes,
        total_size,
        on_progress,
    )
}

fn stream_to_file(
    mut reader: impl Read,
    dest: &Path,
    max_bytes: u64,
    total_size: Option<u64>,
    mut on_progress: impl FnMut(u64, Option<u64>) -> bool,
) -> AppResult<u64> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let part = dest.with_extension("part");
    let _ = std::fs::remove_file(&part);
    let mut file = std::fs::File::create(&part)?;
    let mut buffer = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|e| AppError::io(format!("读取下载数据失败：{e}")))?;
        if read == 0 {
            break;
        }
        total = total.saturating_add(read as u64);
        if total > max_bytes {
            drop(file);
            let _ = std::fs::remove_file(&part);
            return Err(AppError::io(format!(
                "下载内容超过上限 {} MB",
                max_bytes / (1024 * 1024)
            )));
        }
        file.write_all(&buffer[..read])?;
        if !on_progress(total, total_size) {
            drop(file);
            let _ = std::fs::remove_file(&part);
            return Err(AppError::new(crate::error::codes::CANCELLED, "已取消下载"));
        }
    }
    file.flush()?;
    drop(file);
    std::fs::rename(&part, dest)?;
    if !on_progress(total, total_size) {
        let _ = std::fs::remove_file(dest);
        return Err(AppError::new(crate::error::codes::CANCELLED, "已取消下载"));
    }
    Ok(total)
}

/// Phase 1 of a skill update (no DB/state lock held): fetch, download, extract into staging.
pub struct PreparedSkillUpdate {
    pub staging: PathBuf,
    pub content: PathBuf,
    pub remote_sha: String,
    pub remote_ref: String,
}

impl PreparedSkillUpdate {
    pub fn cleanup(&self) {
        let _ = std::fs::remove_dir_all(&self.staging);
    }
}

pub fn prepare_skill_update(
    workspace: &Workspace,
    source: &PackSource,
) -> AppResult<PreparedSkillUpdate> {
    prepare_skill_update_with(workspace, source, &|_| {}, &|_, _| true, &|| false)
}

/// Like `prepare_skill_update`, but reports phases (`check` / `download` / `extract`), streams
/// download progress (returning `false` aborts the transfer) and honours cancellation between
/// phases. Every failure path cleans up the staging directory.
pub fn prepare_skill_update_with(
    workspace: &Workspace,
    source: &PackSource,
    on_phase: &dyn Fn(&str),
    on_download: &dyn Fn(u64, Option<u64>) -> bool,
    is_cancelled: &dyn Fn() -> bool,
) -> AppResult<PreparedSkillUpdate> {
    let cancelled = || AppError::new(crate::error::codes::CANCELLED, "已取消更新");
    if source.owner.is_empty() || source.repo_slug.is_empty() {
        return Err(AppError::invalid("该技能没有登记官方来源仓库，无法更新"));
    }
    if is_cancelled() {
        return Err(cancelled());
    }
    on_phase("check");
    let (remote_sha, branch) = fetch_remote_head(&source.owner, &source.repo_slug, &source.branch)
        .map_err(|e| AppError::io(format!("检查远端版本失败：{e}")))?;
    if is_cancelled() {
        return Err(cancelled());
    }
    let staging = unique_staging_dir(workspace, &format!("update-{}", source.slug))?;
    let zip_path = staging.join("package.zip");
    let url = format!(
        "https://codeload.github.com/{}/{}/zip/refs/heads/{}",
        encode_segment(&source.owner),
        encode_segment(&source.repo_slug),
        encode_segment(&branch)
    );
    on_phase("download");
    if let Err(err) = download_url_to_file_with(
        &url,
        &zip_path,
        MAX_SKILL_ZIP_BYTES,
        15,
        90,
        |done, total| on_download(done, total) && !is_cancelled(),
    ) {
        let _ = std::fs::remove_dir_all(&staging);
        if err.code == crate::error::codes::CANCELLED || is_cancelled() {
            return Err(cancelled());
        }
        return Err(err);
    }
    if is_cancelled() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(cancelled());
    }
    on_phase("extract");
    let extracted = staging.join("extracted");
    let subpath = source.subpath.trim();
    let extract_result = extract_zip_filtered(
        &zip_path,
        &extracted,
        1,
        if subpath.is_empty() {
            None
        } else {
            Some(subpath)
        },
        MAX_SKILL_EXTRACT_BYTES,
        MAX_SKILL_EXTRACT_FILES,
    );
    let _ = std::fs::remove_file(&zip_path);
    if let Err(err) = extract_result {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(err);
    }
    let content = effective_root(&extracted);
    if find_first_skill_md(&content).is_none() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(AppError::invalid(
            "下载内容中没有找到 SKILL.md（可能子目录或分支配置有误），已放弃更新",
        ));
    }
    let canonical_content = std::fs::canonicalize(&content)?;
    let canonical_staging = std::fs::canonicalize(&staging)?;
    if !is_under(&canonical_content, &canonical_staging) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(AppError::path_escape("更新内容越出了暂存目录，已拒绝"));
    }
    if is_cancelled() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(cancelled());
    }
    Ok(PreparedSkillUpdate {
        staging,
        content: canonical_content,
        remote_sha,
        remote_ref: branch,
    })
}

/// Phase 2 (caller holds the core lock): swap directories with backup, rescan, relink.
pub fn apply_skill_update(
    conn: &mut Connection,
    workspace: &Workspace,
    agents: &[AgentDef],
    slug: &str,
    prepared: &PreparedSkillUpdate,
) -> AppResult<SkillUpdateResult> {
    let dest = std::fs::canonicalize(workspace.packs_dir.join(slug))
        .map_err(|_| AppError::not_found(format!("技能目录不存在：{slug}")))?;
    if !is_under(&dest, &workspace.packs_dir) {
        return Err(AppError::path_escape("技能目录越过了 vault/_packs"));
    }
    let previous_version = db::get_pack_version(conn, slug)?;
    let backup = backup_pack_dir(workspace, &dest, slug, &previous_version, "update")?;
    if let Err(err) = std::fs::rename(&prepared.content, &dest) {
        let _ = std::fs::rename(&backup, &dest);
        return Err(AppError::io(format!("替换技能目录失败，已回滚：{err}")));
    }
    prepared.cleanup();

    // The replaced directory must always be rescanned, even when the new content happens to
    // produce the same fingerprint (identical file sizes + mtimes, e.g. zip timestamps).
    let mut fps = db::get_fingerprints(conn)?;
    fps.remove(slug);
    let outcome = crate::scanner::scan_packs(&workspace.packs_dir, &fps, false, |_| {})?;
    db::apply_scan(conn, &outcome, false)?;
    let warnings = crate::mounts::reconcile_mounts(conn, agents, &workspace.packs_dir)?;
    let checked_at = now_string();
    let new_version = format!(
        "{}@{}",
        prepared.remote_ref,
        &prepared.remote_sha[..7.min(prepared.remote_sha.len())]
    );
    conn.execute(
        "UPDATE packs SET version = ?1 WHERE slug = ?2",
        rusqlite::params![new_version, slug],
    )?;
    let info = SkillUpdateInfo {
        slug: slug.to_string(),
        status: "up_to_date".into(),
        local_version: new_version,
        remote_sha: prepared.remote_sha.clone(),
        remote_ref: prepared.remote_ref.clone(),
        checked_at,
        message: format!("已更新，旧版本备份在 {}", backup.display()),
        official_url: String::new(),
    };
    db::save_pack_update(conn, &info)?;
    let sub_skills: i64 = conn.query_row(
        "SELECT skill_count FROM packs WHERE slug = ?1",
        rusqlite::params![slug],
        |row| row.get(0),
    )?;
    Ok(SkillUpdateResult {
        slug: slug.to_string(),
        backup_path: backup.to_string_lossy().to_string(),
        sub_skills: sub_skills.max(0) as usize,
        message: if warnings.is_empty() {
            format!("已更新 {slug}，旧版本已备份")
        } else {
            format!("已更新 {slug}；注意：{}", warnings.join("；"))
        },
    })
}

// ---------------------------------------------------------------------------
// Skill backups and rollback (V1.3.3 §18.3)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupMeta {
    #[serde(default)]
    slug: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    reason: String,
    #[serde(default)]
    created_at: String,
}

fn backup_root(workspace: &Workspace) -> PathBuf {
    workspace.root.join("_archive").join("pack-backups")
}

/// Parses the `<YYYYMMDD>-<HHMMSS>[-<millis>]` suffix of a backup directory name.
fn backup_created_at(suffix: &str) -> Option<String> {
    let parts: Vec<&str> = suffix.split('-').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let date = parts[0];
    let time = parts[1];
    if date.len() != 8 || !date.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if time.len() != 6 || !time.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if let Some(millis) = parts.get(2) {
        if millis.is_empty() || !millis.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
    }
    Some(format!(
        "{}-{}-{} {}:{}:{}",
        &date[0..4],
        &date[4..6],
        &date[6..8],
        &time[0..2],
        &time[2..4],
        &time[4..6]
    ))
}

/// Moves `dest` into `<workspace>/_archive/pack-backups/<slug>-<stamp>[-<millis>]` and writes a
/// best-effort sidecar `<name>.json` recording the version and reason for later rollback.
fn backup_pack_dir(
    workspace: &Workspace,
    dest: &Path,
    slug: &str,
    version: &str,
    reason: &str,
) -> AppResult<PathBuf> {
    let root = backup_root(workspace);
    std::fs::create_dir_all(&root)?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let mut name = format!("{slug}-{stamp}");
    if root.join(&name).exists() {
        let millis = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        name = format!("{slug}-{stamp}-{millis}");
    }
    let backup = root.join(&name);
    std::fs::rename(dest, &backup).map_err(|e| {
        AppError::io(format!(
            "无法备份现有技能目录（可能被占用）：{}（{e}）",
            dest.display()
        ))
    })?;
    let meta = BackupMeta {
        slug: slug.to_string(),
        version: version.to_string(),
        reason: reason.to_string(),
        created_at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
    };
    if let Ok(json) = serde_json::to_string_pretty(&meta) {
        let _ = std::fs::write(root.join(format!("{name}.json")), json);
    }
    Ok(backup)
}

fn read_backup_meta(root: &Path, name: &str) -> Option<BackupMeta> {
    let raw = std::fs::read_to_string(root.join(format!("{name}.json"))).ok()?;
    serde_json::from_str::<BackupMeta>(&raw).ok()
}

/// Lists backups for `slug`, newest first. Only directories with the timestamp suffix are
/// returned; anything else (including sidecar `.json` files) is ignored.
pub fn list_skill_backups(workspace: &Workspace, slug: &str) -> AppResult<Vec<SkillBackup>> {
    crate::paths::validate_mount_name(slug)?;
    let root = backup_root(workspace);
    if !root.is_dir() {
        return Ok(Vec::new());
    }
    let prefix = format!("{slug}-");
    let mut found: Vec<(String, SkillBackup)> = Vec::new();
    for entry in std::fs::read_dir(&root)? {
        let Ok(entry) = entry else {
            continue;
        };
        if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(suffix) = name.strip_prefix(&prefix) else {
            continue;
        };
        let Some(created_at) = backup_created_at(suffix) else {
            continue;
        };
        let meta = read_backup_meta(&root, &name);
        found.push((
            suffix.to_string(),
            SkillBackup {
                name: name.clone(),
                slug: slug.to_string(),
                path: crate::paths::simplify_path(&entry.path()),
                created_at,
                version: meta.as_ref().map(|m| m.version.clone()).unwrap_or_default(),
                reason: meta
                    .as_ref()
                    .map(|m| m.reason.clone())
                    .filter(|value| !value.is_empty())
                    .unwrap_or_else(|| "update".to_string()),
            },
        ));
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(found.into_iter().map(|(_, item)| item).collect())
}

/// Resolves a backup name (or the newest backup when `backup` is `None`) to a validated directory
/// inside `<workspace>/_archive/pack-backups/`.
pub fn resolve_skill_backup(
    workspace: &Workspace,
    slug: &str,
    backup: Option<&str>,
) -> AppResult<(PathBuf, SkillBackup)> {
    let backups = list_skill_backups(workspace, slug)?;
    let chosen = match backup.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => backups
            .into_iter()
            .find(|item| item.name == name)
            .ok_or_else(|| AppError::not_found(format!("未找到备份：{name}")))?,
        None => backups
            .into_iter()
            .next()
            .ok_or_else(|| AppError::not_found(format!("技能 {slug} 还没有可回滚的历史备份")))?,
    };
    let root = backup_root(workspace);
    let canonical_root = std::fs::canonicalize(&root).unwrap_or(root);
    let path = std::fs::canonicalize(canonical_root.join(&chosen.name))
        .map_err(|_| AppError::not_found(format!("备份目录不存在：{}", chosen.name)))?;
    if !is_under(&path, &canonical_root) {
        return Err(AppError::path_escape("备份路径越出了 pack-backups 目录"));
    }
    if !path.is_dir() {
        return Err(AppError::invalid(format!("备份不是目录：{}", chosen.name)));
    }
    Ok((path, chosen))
}

/// Restores a backup into `vault/_packs/<slug>` after backing up the current version (so the
/// rollback itself can be undone by rolling forward). Caller holds the core lock.
pub fn apply_skill_rollback(
    conn: &mut Connection,
    workspace: &Workspace,
    agents: &[AgentDef],
    slug: &str,
    backup: Option<&str>,
) -> AppResult<SkillUpdateResult> {
    let (backup_path, chosen) = resolve_skill_backup(workspace, slug, backup)?;
    let dest = std::fs::canonicalize(workspace.packs_dir.join(slug))
        .map_err(|_| AppError::not_found(format!("技能目录不存在：{slug}")))?;
    if !is_under(&dest, &workspace.packs_dir) {
        return Err(AppError::path_escape("技能目录越过了 vault/_packs"));
    }
    let current_version = db::get_pack_version(conn, slug)?;
    let safety = backup_pack_dir(workspace, &dest, slug, &current_version, "rollback")?;
    if let Err(err) = std::fs::rename(&backup_path, &dest) {
        let _ = std::fs::rename(&safety, &dest);
        return Err(AppError::io(format!(
            "用备份替换技能目录失败，已还原当前版本：{err}"
        )));
    }
    let _ = std::fs::remove_file(backup_root(workspace).join(format!("{}.json", chosen.name)));

    // The replaced directory must always be rescanned, even when the new content happens to
    // produce the same fingerprint (identical file sizes + mtimes, e.g. zip timestamps).
    let mut fps = db::get_fingerprints(conn)?;
    fps.remove(slug);
    let outcome = crate::scanner::scan_packs(&workspace.packs_dir, &fps, false, |_| {})?;
    db::apply_scan(conn, &outcome, false)?;
    let warnings = crate::mounts::reconcile_mounts(conn, agents, &workspace.packs_dir)?;
    let restored_version = if !chosen.version.trim().is_empty() {
        chosen.version.clone()
    } else {
        db::get_pack_root_version(conn, slug)?
    };
    conn.execute(
        "UPDATE packs SET version = ?1 WHERE slug = ?2",
        rusqlite::params![restored_version, slug],
    )?;
    if let Some(mut info) = db::get_pack_update(conn, slug)? {
        if !info.remote_sha.trim().is_empty() {
            info.status = "update_available".to_string();
            info.local_version = restored_version.clone();
            info.checked_at = now_string();
            info.message = format!(
                "已回滚到备份 {}（{}）；可再次更新到最新提交",
                chosen.name, chosen.created_at
            );
            db::save_pack_update(conn, &info)?;
        }
    }
    let sub_skills: i64 = conn.query_row(
        "SELECT skill_count FROM packs WHERE slug = ?1",
        rusqlite::params![slug],
        |row| row.get(0),
    )?;
    let message = format!(
        "已回滚 {slug} 到 {} 的备份；回滚前版本已备份到 {}",
        chosen.created_at,
        safety.display()
    );
    Ok(SkillUpdateResult {
        slug: slug.to_string(),
        backup_path: safety.to_string_lossy().to_string(),
        sub_skills: sub_skills.max(0) as usize,
        message: if warnings.is_empty() {
            message
        } else {
            format!("{message}；注意：{}", warnings.join("；"))
        },
    })
}

// ---------------------------------------------------------------------------
// Application self-update (GitHub Releases)
// ---------------------------------------------------------------------------

pub fn validate_download_url(url: &str) -> AppResult<()> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") || trimmed.len() > 2048 {
        return Err(AppError::invalid("下载地址必须是合法的 https:// 链接"));
    }
    let rest = &trimmed["https://".len()..];
    let authority = rest.split('/').next().unwrap_or("");
    if authority.contains('@') || authority.contains('\\') {
        return Err(AppError::invalid("下载地址格式不合法"));
    }
    let host = authority.split(':').next().unwrap_or("").to_lowercase();
    let allowed = [
        "github.com",
        "objects.githubusercontent.com",
        "api.github.com",
    ];
    if !allowed.contains(&host.as_str()) {
        return Err(AppError::invalid(format!("不允许的下载域名：{host}")));
    }
    Ok(())
}

pub fn validate_asset_filename(name: &str) -> AppResult<String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.len() > 160
        || trimmed.contains("..")
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err(AppError::invalid("安装包文件名不合法"));
    }
    let lower = trimmed.to_lowercase();
    if !(lower.ends_with(".exe") || lower.ends_with(".zip")) {
        return Err(AppError::invalid("只允许下载 .exe 或 .zip 更新包"));
    }
    Ok(trimmed.to_string())
}

fn parse_release_tag_from_url(url: &str) -> Option<String> {
    let marker = "/releases/tag/";
    let start = url.find(marker)? + marker.len();
    let rest = &url[start..];
    let tag = rest
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .trim_matches('/');
    if tag.is_empty() {
        None
    } else {
        Some(tag.to_string())
    }
}

fn parse_release_assets_html(body: &str) -> Vec<AppUpdateAsset> {
    let mut assets: Vec<AppUpdateAsset> = Vec::new();
    let marker = "/releases/download/";
    let size_re = Regex::new(r"(?i)(\d+(?:\.\d+)?)\s*(KB|MB|GB)").ok();
    let mut offset = 0usize;
    while let Some(pos) = body[offset..].find(marker) {
        let abs = offset + pos;
        let Some(href_start) = body[..abs].rfind("href=\"").map(|index| index + 6) else {
            offset = abs + marker.len();
            continue;
        };
        let Some(end_rel) = body[abs..].find('"') else {
            break;
        };
        let href = &body[href_start..abs + end_rel];
        let name = href.rsplit('/').next().unwrap_or("").trim().to_string();
        let url = if href.starts_with("http://") || href.starts_with("https://") {
            href.to_string()
        } else if href.starts_with('/') {
            format!("https://github.com{href}")
        } else {
            format!("https://github.com/{href}")
        };
        if !name.is_empty()
            && asset_score(&name) > 0
            && !assets.iter().any(|asset| asset.name == name)
        {
            let after: String = body[abs + end_rel..].chars().take(5000).collect();
            let size = size_re
                .as_ref()
                .and_then(|regex| regex.captures(&after))
                .and_then(|caps| {
                    let value: f64 = caps[1].parse().ok()?;
                    let multiplier = match caps[2].to_ascii_uppercase().as_str() {
                        "KB" => 1024.0,
                        "MB" => 1024.0 * 1024.0,
                        "GB" => 1024.0 * 1024.0 * 1024.0,
                        _ => 1.0,
                    };
                    Some((value * multiplier) as u64)
                })
                .unwrap_or(0);
            assets.push(AppUpdateAsset { name, url, size });
        }
        offset = abs + end_rel;
    }
    assets.sort_by_key(|asset| std::cmp::Reverse(asset_score(&asset.name)));
    assets
}

fn check_app_update_web(repo: &str, current_version: &str, checked_at: &str) -> AppUpdateInfo {
    let agent = http_agent(10, 15);
    let latest_url = format!("https://github.com/{repo}/releases/latest");
    let response = agent
        .get(&latest_url)
        .set("Accept", "text/html,application/xhtml+xml")
        .call();
    let response = match response {
        Ok(resp) => resp,
        Err(ureq::Error::Status(404, _)) => {
            let mut info = AppUpdateInfo::error(current_version, "仓库尚未发布任何 Release");
            info.status = "no_release".into();
            info.checked_at = checked_at.to_string();
            return info;
        }
        Err(ureq::Error::Status(code, _)) => {
            let mut info = AppUpdateInfo::error(
                current_version,
                format!("检查更新失败：GitHub 返回 HTTP {code}"),
            );
            info.checked_at = checked_at.to_string();
            return info;
        }
        Err(ureq::Error::Transport(transport)) => {
            let mut info =
                AppUpdateInfo::error(current_version, format!("网络不可达：{transport}"));
            info.checked_at = checked_at.to_string();
            return info;
        }
    };
    let final_url = response.get_url().to_string();
    let tag = match parse_release_tag_from_url(&final_url) {
        Some(tag) => tag,
        None => {
            let no_release = final_url.trim_end_matches('/').ends_with("/releases");
            let mut info = if no_release {
                let mut info = AppUpdateInfo::error(current_version, "仓库尚未发布任何 Release");
                info.status = "no_release".into();
                info
            } else {
                AppUpdateInfo::error(current_version, "Release 页面中未能解析版本号")
            };
            info.checked_at = checked_at.to_string();
            return info;
        }
    };
    let latest = tag.trim_start_matches(['v', 'V']).to_string();
    let expanded_url = format!(
        "https://github.com/{repo}/releases/expanded_assets/{}",
        encode_segment(&tag)
    );
    let body = agent
        .get(&expanded_url)
        .set("Accept", "text/html")
        .call()
        .ok()
        .and_then(|resp| resp.into_string().ok())
        .unwrap_or_default();
    let assets = parse_release_assets_html(&body);
    let release_url = format!(
        "https://github.com/{repo}/releases/tag/{}",
        encode_segment(&tag)
    );
    let notes = agent
        .get(&release_url)
        .set("Accept", "text/html")
        .call()
        .ok()
        .and_then(|resp| resp.into_string().ok())
        .and_then(|html| {
            html_between(html.as_str(), "<meta name=\"description\" content=\"", "\"")
                .or_else(|| {
                    html_between(
                        html.as_str(),
                        "<meta property=\"og:description\" content=\"",
                        "\"",
                    )
                })
                .map(|value| decode_html_entities(value.trim()))
        })
        .map(|text| truncate_text(&text, 4000))
        .unwrap_or_default();
    let has_update = is_newer_version(&latest, current_version);
    AppUpdateInfo {
        status: if has_update {
            "update_available".into()
        } else {
            "up_to_date".into()
        },
        current_version: current_version.to_string(),
        latest_version: latest.clone(),
        release_url,
        notes,
        published_at: String::new(),
        assets,
        checked_at: checked_at.to_string(),
        message: if has_update {
            format!("发现新版本 v{latest}（当前 v{current_version}）")
        } else {
            format!("已是最新版本 v{current_version}")
        },
        downloaded_path: None,
    }
}

pub fn check_app_update_remote(repo: &str, current_version: &str) -> AppUpdateInfo {
    let checked_at = now_string();
    let trimmed = repo.trim();
    if trimmed.is_empty() {
        let mut info = AppUpdateInfo::error(current_version, "尚未配置更新源仓库（owner/repo）");
        info.status = "not_configured".into();
        info.checked_at = checked_at;
        return info;
    }
    if db::validate_update_repo(trimmed).is_err() {
        let mut info = AppUpdateInfo::error(current_version, "更新源仓库格式应为 owner/repo");
        info.checked_at = checked_at;
        return info;
    }
    let url = format!("https://api.github.com/repos/{trimmed}/releases/latest");
    let agent = http_agent(10, 15);
    let response = agent
        .get(&url)
        .set("Accept", "application/vnd.github+json")
        .call();
    let value: serde_json::Value = match response {
        Ok(resp) => match resp.into_json::<serde_json::Value>() {
            Ok(value) => value,
            Err(err) => {
                let fallback = check_app_update_web(trimmed, current_version, &checked_at);
                if fallback.status != "error" {
                    return fallback;
                }
                let mut info =
                    AppUpdateInfo::error(current_version, format!("解析更新响应失败：{err}"));
                info.checked_at = checked_at;
                return info;
            }
        },
        Err(ureq::Error::Status(404, _)) => {
            let mut info = AppUpdateInfo::error(current_version, "仓库尚未发布任何 Release");
            info.status = "no_release".into();
            info.checked_at = checked_at;
            return info;
        }
        Err(ureq::Error::Status(403 | 429, _)) => {
            let fallback = check_app_update_web(trimmed, current_version, &checked_at);
            if fallback.status != "error" {
                return fallback;
            }
            let mut info = AppUpdateInfo::error(current_version, fallback.message);
            info.checked_at = checked_at;
            return info;
        }
        Err(ureq::Error::Status(code, _)) => {
            let mut info = AppUpdateInfo::error(
                current_version,
                format!("检查更新失败：GitHub 返回 HTTP {code}"),
            );
            info.checked_at = checked_at;
            return info;
        }
        Err(ureq::Error::Transport(transport)) => {
            let mut info =
                AppUpdateInfo::error(current_version, format!("网络不可达：{transport}"));
            info.checked_at = checked_at;
            return info;
        }
    };
    let tag = value
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if tag.is_empty() {
        let mut info = AppUpdateInfo::error(current_version, "Release 缺少版本号（tag_name）");
        info.checked_at = checked_at;
        return info;
    }
    let latest = tag.trim_start_matches(['v', 'V']).to_string();
    let notes = truncate_text(
        value.get("body").and_then(|v| v.as_str()).unwrap_or(""),
        4000,
    );
    let release_url = value
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let published_at = value
        .get("published_at")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let assets: Vec<AppUpdateAsset> = value
        .get("assets")
        .and_then(|v| v.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|asset| {
                    let name = asset.get("name").and_then(|v| v.as_str())?.to_string();
                    let url = asset
                        .get("browser_download_url")
                        .and_then(|v| v.as_str())?
                        .to_string();
                    if asset_score(&name) == 0 {
                        return None;
                    }
                    Some(AppUpdateAsset {
                        name,
                        url,
                        size: asset.get("size").and_then(|v| v.as_u64()).unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let has_update = is_newer_version(&latest, current_version);
    AppUpdateInfo {
        status: if has_update {
            "update_available".into()
        } else {
            "up_to_date".into()
        },
        current_version: current_version.to_string(),
        latest_version: latest.clone(),
        release_url,
        notes,
        published_at,
        assets,
        checked_at,
        message: if has_update {
            format!("发现新版本 v{latest}（当前 v{current_version}）")
        } else {
            format!("已是最新版本 v{current_version}")
        },
        downloaded_path: None,
    }
}

/// Runs a manual or automatic check; optionally auto-downloads the installer when enabled.
pub fn check_app_update_flow(inner: &Arc<AppStateInner>) -> AppResult<AppUpdateInfo> {
    let (repo, auto_download) = {
        let core = inner.core.lock();
        let prefs = db::load_prefs(&core.db, &core.agents)?;
        (prefs.update_repo.clone(), prefs.auto_update_download)
    };
    let current = env!("CARGO_PKG_VERSION");
    let mut info = check_app_update_remote(&repo, current);
    let latest_version = info.latest_version.clone();
    {
        let core = inner.core.lock();
        db::save_app_update_latest(&core.db, &info)?;
    }
    if auto_download && info.status == "update_available" {
        if let Some(asset) = select_best_installer_asset(&info.assets) {
            if crate::tasks::start_app_update_download(inner, &asset.name).is_ok() {
                info.message = format!("发现新版本 v{latest_version}，安装包已加入后台下载队列");
            }
        }
    }
    Ok(info)
}

pub fn download_app_update_asset(
    inner: &Arc<AppStateInner>,
    asset_name: &str,
) -> AppResult<AppUpdateInfo> {
    download_app_update_asset_with(inner, asset_name, |_, _| true)
}

/// Downloads the installer asset, reporting progress and honouring cancellation
/// (the progress callback returns `false` to abort). Used by the background task queue.
pub fn download_app_update_asset_with(
    inner: &Arc<AppStateInner>,
    asset_name: &str,
    on_progress: impl FnMut(u64, Option<u64>) -> bool,
) -> AppResult<AppUpdateInfo> {
    let safe_name = validate_asset_filename(asset_name)?;
    let (mut info, data_dir) = {
        let core = inner.core.lock();
        let info = db::get_app_update_latest(&core.db)?
            .ok_or_else(|| AppError::not_found("请先检查更新"))?;
        (info, inner.data_dir.clone())
    };
    let asset = info
        .assets
        .iter()
        .find(|asset| asset.name == asset_name)
        .cloned()
        .ok_or_else(|| AppError::not_found("该安装包不在最近一次 Release 资产列表中"))?;
    validate_download_url(&asset.url)?;
    if asset.size > MAX_APP_ASSET_BYTES {
        return Err(AppError::invalid("安装包体积超过下载上限"));
    }
    std::fs::create_dir_all(data_dir.join("updates"))?;
    let dest = data_dir.join("updates").join(&safe_name);
    download_url_to_file_with(&asset.url, &dest, MAX_APP_ASSET_BYTES, 15, 120, on_progress)?;
    info.downloaded_path = Some(dest.to_string_lossy().to_string());
    info.message = format!("新版本 v{} 安装包已下载", info.latest_version);
    {
        let core = inner.core.lock();
        db::save_app_update_latest(&core.db, &info)?;
    }
    Ok(info)
}

fn parse_timestamp(value: &str) -> Option<chrono::NaiveDateTime> {
    chrono::NaiveDateTime::parse_from_str(value.trim(), "%Y-%m-%d %H:%M:%S").ok()
}

/// Called by the frontend a few seconds after the UI is ready. Never touches startup path.
/// When enabled and the configured interval has elapsed, enqueues the skill-update
/// scan and/or the app-update check through the unified background task queue.
pub fn maybe_auto_update(inner: &Arc<AppStateInner>) -> AppResult<AutoUpdateResult> {
    let (auto_check, interval_days, repo, last_app, last_skill) = {
        let core = inner.core.lock();
        let prefs = db::load_prefs(&core.db, &core.agents)?;
        let last_app = db::meta_get(&core.db, "last_update_check_at")?.unwrap_or_default();
        let last_skill = db::meta_get(&core.db, "last_skill_scan_at")?.unwrap_or_default();
        (
            prefs.auto_check_updates,
            prefs.auto_check_interval_days,
            prefs.update_repo.clone(),
            last_app,
            last_skill,
        )
    };
    let now = chrono::Local::now().naive_local();
    let due_since = |last: &str| -> bool {
        match parse_timestamp(last) {
            Some(last_dt) => (now - last_dt).num_days() >= i64::from(interval_days),
            None => true,
        }
    };
    if !auto_check {
        return Ok(AutoUpdateResult {
            skipped: true,
            info: None,
        });
    }
    // Auto skill-update scan: enqueued into the unified background task channel.
    if due_since(&last_skill) {
        let _ = crate::tasks::start_skill_update_scan(inner);
    }
    if repo.trim().is_empty() || !due_since(&last_app) {
        return Ok(AutoUpdateResult {
            skipped: true,
            info: None,
        });
    }
    let info = check_app_update_flow(inner)?;
    Ok(AutoUpdateResult {
        skipped: false,
        info: Some(info),
    })
}

pub fn install_downloaded_app_update(inner: &Arc<AppStateInner>, app: &AppHandle) -> AppResult<()> {
    let (info, data_dir) = {
        let core = inner.core.lock();
        let info = db::get_app_update_latest(&core.db)?
            .ok_or_else(|| AppError::not_found("请先检查并下载更新"))?;
        (info, inner.data_dir.clone())
    };
    let path = info
        .downloaded_path
        .as_deref()
        .map(PathBuf::from)
        .ok_or_else(|| AppError::invalid("还没有下载更新安装包"))?;
    let canonical = std::fs::canonicalize(&path)
        .map_err(|_| AppError::not_found("已下载的安装包不存在，请重新下载"))?;
    let updates_dir = std::fs::canonicalize(data_dir.join("updates"))
        .map_err(|_| AppError::not_found("更新目录不存在"))?;
    if !is_under(&canonical, &updates_dir) {
        return Err(AppError::path_escape("只能安装下载目录内的安装包"));
    }
    if !canonical
        .extension()
        .map(|e| e.eq_ignore_ascii_case("exe"))
        .unwrap_or(false)
    {
        return Err(AppError::invalid(
            "只有 .exe 安装包可以自动安装；.zip 请手动解压",
        ));
    }
    let exe = std::env::current_exe()?;
    let exe_dir = exe
        .parent()
        .ok_or_else(|| AppError::internal("无法确定当前安装目录"))?
        .to_path_buf();
    let pid = std::process::id();
    let ps_quote = |value: &str| value.replace('\'', "''");
    let script = format!(
        "$p = Get-Process -Id {pid} -ErrorAction SilentlyContinue; if ($p) {{ $null = $p.WaitForExit(30000) }}; Start-Process -FilePath '{}' -ArgumentList '/S','/D={}' -Wait",
        ps_quote(&canonical.to_string_lossy()),
        ps_quote(&exe_dir.to_string_lossy())
    );
    let mut command = std::process::Command::new("powershell.exe");
    command
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &script,
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
        .spawn()
        .map_err(|e| AppError::io(format!("无法启动安装助手：{e}")))?;
    app.exit(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(version: &str, owner: &str) -> PackSource {
        PackSource {
            slug: "demo".into(),
            name: "demo".into(),
            owner: owner.into(),
            repo_slug: "repo".into(),
            branch: "main".into(),
            subpath: String::new(),
            url: "https://github.com/o/r".into(),
            version: version.into(),
        }
    }

    #[test]
    fn release_web_fallback_parses_tag_and_assets() {
        assert_eq!(
            parse_release_tag_from_url("https://github.com/a/b/releases/tag/v1.2.0").as_deref(),
            Some("v1.2.0")
        );
        assert!(parse_release_tag_from_url("https://github.com/a/b/releases").is_none());
        let html = r#"
          <a href="/a/b/releases/download/v1.2.0/SHA256SUMS.txt"><span>SHA256SUMS.txt</span></a>
          <span>1.2 KB</span>
          <a href="/a/b/releases/download/v1.2.0/SkillManager_1.2.0_x64-portable.zip"><span>SkillManager_1.2.0_x64-portable.zip</span></a>
          <span>5.21 MB</span>
          <a href="/a/b/releases/download/v1.2.0/SkillManager_1.2.0_x64-setup.exe"><span>SkillManager_1.2.0_x64-setup.exe</span></a>
          <span>5.86 MB</span>
        "#;
        let assets = parse_release_assets_html(html);
        assert_eq!(assets.len(), 2);
        assert_eq!(assets[0].name, "SkillManager_1.2.0_x64-setup.exe");
        assert_eq!(
            assets[0].url,
            "https://github.com/a/b/releases/download/v1.2.0/SkillManager_1.2.0_x64-setup.exe"
        );
        assert!(assets[0].size > 5 * 1024 * 1024);
        assert_eq!(assets[1].name, "SkillManager_1.2.0_x64-portable.zip");
    }

    #[test]
    fn system_proxy_settings_are_normalized_for_ureq() {
        assert_eq!(
            parse_proxy_server("127.0.0.1:10808"),
            Some("http://127.0.0.1:10808".into())
        );
        assert_eq!(
            parse_proxy_server("http=127.0.0.1:1;https=127.0.0.1:2"),
            Some("http://127.0.0.1:2".into())
        );
        assert_eq!(
            normalize_proxy("http://127.0.0.1:8080/"),
            Some("http://127.0.0.1:8080/".into())
        );
        assert_eq!(normalize_proxy("socks5://127.0.0.1:1080"), None);
        assert_eq!(parse_proxy_server(""), None);
    }

    #[test]
    fn github_html_metadata_parser_extracts_description_branch_and_license() {
        let html = r#"<html><head><meta name="description" content="An agentic skills framework &amp; methodology. - acme/skills"></head><body><script>{"defaultBranch":"trunk","license":{"spdxId":"MIT"}}</script></body></html>"#;
        let info = parse_github_repo_html(html, "acme", "skills").unwrap();
        assert_eq!(
            info.description,
            "An agentic skills framework & methodology."
        );
        assert_eq!(info.default_branch, "trunk");
        assert_eq!(info.license, "MIT");
        assert!(parse_github_repo_html("<html></html>", "acme", "skills").is_none());
    }

    #[test]
    fn semver_comparison_handles_prefix_and_patch() {
        assert!(is_newer_version("v1.1.0", "1.0.0"));
        assert!(is_newer_version("1.10.0", "1.2.0"));
        assert!(!is_newer_version("v1.1.0", "1.1.0"));
        assert!(!is_newer_version("1.0.9", "1.1.0"));
        assert!(is_newer_version("2.0.0-beta", "1.9.9"));
    }

    #[test]
    fn stream_to_file_reports_progress_and_honours_cancellation() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("a.zip");
        let payload = vec![7u8; 200 * 1024];
        let mut seen: Vec<(u64, Option<u64>)> = Vec::new();
        let written = stream_to_file(
            std::io::Cursor::new(&payload),
            &dest,
            1024 * 1024,
            Some(payload.len() as u64),
            |done, total| {
                seen.push((done, total));
                true
            },
        )
        .unwrap();
        assert_eq!(written, payload.len() as u64);
        assert_eq!(std::fs::read(&dest).unwrap(), payload);
        assert!(seen.len() >= 2);
        assert_eq!(
            seen.last().copied(),
            Some((payload.len() as u64, Some(payload.len() as u64)))
        );

        let dest2 = tmp.path().join("b.zip");
        let err = stream_to_file(
            std::io::Cursor::new(&payload),
            &dest2,
            1024 * 1024,
            None,
            |_, _| false,
        )
        .unwrap_err();
        assert_eq!(err.code, crate::error::codes::CANCELLED);
        assert!(!dest2.exists());
        assert!(!dest2.with_extension("part").exists());

        let over = tmp.path().join("c.zip");
        let err = stream_to_file(std::io::Cursor::new(&payload), &over, 1024, None, |_, _| {
            true
        })
        .unwrap_err();
        assert_eq!(err.code, crate::error::codes::IO);
        assert!(!over.with_extension("part").exists());
    }

    #[test]
    fn atom_parser_extracts_first_commit_sha() {
        let atom = r#"<feed><entry><id>tag:github.com,2008:Grit::Commit/0123456789abcdef0123456789abcdef01234567</id></entry><entry><id>tag:github.com,2008:Grit::Commit/ffffffffffffffffffffffffffffffffffffffff</id></entry></feed>"#;
        assert_eq!(
            parse_atom_head_sha(atom).as_deref(),
            Some("0123456789abcdef0123456789abcdef01234567")
        );
        assert!(parse_atom_head_sha("<feed></feed>").is_none());
    }

    #[test]
    fn skill_update_status_logic() {
        let src = source("main@abcdef1", "owner");
        let local_match = evaluate_skill_update(
            &src,
            None,
            Ok((
                "abcdef1234567890abcdef1234567890abcdef12".into(),
                "main".into(),
            )),
            "now",
        );
        assert_eq!(local_match.status, "up_to_date");

        let baseline = evaluate_skill_update(
            &source("v1.2.3", "owner"),
            None,
            Ok((
                "1111111111111111111111111111111111111111".into(),
                "main".into(),
            )),
            "now",
        );
        assert_eq!(baseline.status, "baseline");
        assert_eq!(baseline.remote_sha.len(), 40);

        let newer = evaluate_skill_update(
            &source("v1.2.3", "owner"),
            Some("1111111111111111111111111111111111111111"),
            Ok((
                "2222222222222222222222222222222222222222".into(),
                "main".into(),
            )),
            "now",
        );
        assert_eq!(newer.status, "update_available");

        let error = evaluate_skill_update(&src, None, Err("网络不可达".into()), "now");
        assert_eq!(error.status, "error");
        assert!(error.message.contains("网络不可达"));

        let missing = evaluate_skill_update(
            &source("x", ""),
            None,
            Ok(("a".into(), "main".into())),
            "now",
        );
        assert_eq!(missing.status, "not_configured");
    }

    #[test]
    fn installer_asset_selection_and_url_validation() {
        let assets = vec![
            AppUpdateAsset {
                name: "SkillManager_1.1.0_x64-portable.zip".into(),
                url: "https://github.com/o/r/releases/download/v1.1.0/a.zip".into(),
                size: 1,
            },
            AppUpdateAsset {
                name: "SkillManager_1.1.0_x64-setup.exe".into(),
                url: "https://github.com/o/r/releases/download/v1.1.0/a-setup.exe".into(),
                size: 2,
            },
            AppUpdateAsset {
                name: "SkillManager_1.1.0.exe".into(),
                url: "https://github.com/o/r/releases/download/v1.1.0/a.exe".into(),
                size: 3,
            },
        ];
        let best = select_best_installer_asset(&assets).unwrap();
        assert!(best.name.contains("setup.exe"));

        assert!(validate_download_url("https://github.com/o/r/releases/download/v1/a.exe").is_ok());
        assert!(validate_download_url("https://objects.githubusercontent.com/x").is_ok());
        assert!(validate_download_url("http://github.com/x").is_err());
        assert!(validate_download_url("https://evil.example.com/x.exe").is_err());
        assert!(validate_download_url("https://github.com@evil.com/x.exe").is_err());
        assert!(validate_asset_filename("SkillManager_1.1.0_x64-setup.exe").is_ok());
        assert!(validate_asset_filename("../evil.exe").is_err());
        assert!(validate_asset_filename("run.bat").is_err());
    }

    #[test]
    fn app_update_rejects_empty_repo_without_network() {
        let info = check_app_update_remote("", "1.1.0");
        assert_eq!(info.status, "not_configured");
        let bad = check_app_update_remote("bad repo", "1.1.0");
        assert_eq!(bad.status, "error");
    }

    #[test]
    fn backup_names_parse_and_list_in_reverse_time_order() {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        let packs = root.join("vault").join("_packs");
        std::fs::create_dir_all(packs.join("demo")).unwrap();
        let workspace = Workspace {
            root: root.clone(),
            packs_dir: std::fs::canonicalize(&packs).unwrap(),
        };
        assert!(list_skill_backups(&workspace, "demo").unwrap().is_empty());

        let backups = root.join("_archive").join("pack-backups");
        std::fs::create_dir_all(&backups).unwrap();
        for name in [
            "demo-20261224-100000",
            "demo-20261224-100000-250",
            "demo-20261224-090000",
            "demo-20261223-235959",
            "demo-extra-20261224-100000",
            "other-20261224-100000",
        ] {
            std::fs::create_dir_all(backups.join(name)).unwrap();
        }
        std::fs::write(backups.join("demo-20261224-100000.json"), "not json").unwrap();
        std::fs::write(
            backups.join("demo-20261224-090000.json"),
            r#"{"slug":"demo","version":"1.2.0","reason":"rollback","createdAt":"2026-12-24 09:00:00"}"#,
        )
        .unwrap();

        let listed = list_skill_backups(&workspace, "demo").unwrap();
        let names: Vec<&str> = listed.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "demo-20261224-100000-250",
                "demo-20261224-100000",
                "demo-20261224-090000",
                "demo-20261223-235959",
            ]
        );
        assert_eq!(listed[0].created_at, "2026-12-24 10:00:00");
        assert_eq!(listed[0].reason, "update");
        assert_eq!(listed[0].version, "");
        assert_eq!(listed[2].version, "1.2.0");
        assert_eq!(listed[2].reason, "rollback");

        assert_eq!(
            resolve_skill_backup(&workspace, "demo", Some("missing"))
                .unwrap_err()
                .code,
            crate::error::codes::NOT_FOUND
        );
        assert_eq!(
            resolve_skill_backup(&workspace, "demo", Some("../other-20261224-100000"))
                .unwrap_err()
                .code,
            crate::error::codes::NOT_FOUND
        );
        assert_eq!(
            list_skill_backups(&workspace, "../demo").unwrap_err().code,
            crate::error::codes::INVALID_MOUNT_NAME
        );
        let (path, picked) = resolve_skill_backup(&workspace, "demo", None).unwrap();
        assert_eq!(picked.name, "demo-20261224-100000-250");
        assert!(is_under(&path, &backups));
    }

    #[test]
    fn backup_pack_dir_moves_directory_and_writes_sidecar() {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        let packs = root.join("vault").join("_packs");
        let dest = packs.join("demo");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("SKILL.md"), "# demo\n").unwrap();
        let workspace = Workspace {
            root: root.clone(),
            packs_dir: std::fs::canonicalize(&packs).unwrap(),
        };
        let backup = backup_pack_dir(&workspace, &dest, "demo", "main@abc1234", "update").unwrap();
        assert!(!dest.exists());
        assert!(backup.join("SKILL.md").is_file());
        let listed = list_skill_backups(&workspace, "demo").unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].version, "main@abc1234");
        assert_eq!(listed[0].reason, "update");
        assert_eq!(
            listed[0].name,
            backup.file_name().unwrap().to_string_lossy()
        );
    }
}
