use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceFields {
    pub repo: String,
    pub url: String,
    pub owner: String,
    pub repo_slug: String,
    pub branch: String,
    pub subpath: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubRef {
    pub owner: String,
    pub repo: String,
    pub branch: String,
    pub subpath: String,
    pub url: String,
}

fn valid_github_part(part: &str) -> bool {
    !part.is_empty()
        && part.len() <= 100
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) =
                (hex_value(bytes[index + 1]), hex_value(bytes[index + 2]))
            {
                out.push(high * 16 + low);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn parse_http_url(raw: &str) -> AppResult<(String, Vec<String>)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::invalid("官方链接不能为空"));
    }
    if trimmed.chars().count() > 2048 {
        return Err(AppError::invalid("官方链接过长（最多 2048 个字符）"));
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(AppError::invalid("官方链接不能包含空白或控制字符"));
    }
    let normalized = if !trimmed.contains("://")
        && (trimmed.to_ascii_lowercase().starts_with("github.com/")
            || trimmed.to_ascii_lowercase().starts_with("www.github.com/"))
    {
        format!("https://{trimmed}")
    } else {
        trimmed.to_string()
    };
    let Some((scheme, rest)) = normalized.split_once("://") else {
        return Err(AppError::invalid("官方链接需要以 http:// 或 https:// 开头"));
    };
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err(AppError::invalid("官方链接只支持 http 或 https"));
    }
    let rest = rest.split(['#', '?']).next().unwrap_or("");
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    if authority.is_empty() {
        return Err(AppError::invalid("官方链接缺少域名"));
    }
    if authority.contains('@') {
        return Err(AppError::invalid("官方链接不能包含账号或密码信息"));
    }
    let host = authority
        .split(':')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if host.is_empty() || !host.contains('.') {
        return Err(AppError::invalid("官方链接缺少有效域名"));
    }
    let segments: Vec<String> = path
        .split('/')
        .filter(|part| !part.is_empty())
        .map(percent_decode)
        .collect();
    for segment in &segments {
        if segment == "." || segment == ".." || segment.contains(['\\', '\0']) {
            return Err(AppError::invalid("官方链接包含无效路径"));
        }
    }
    Ok((host, segments))
}

pub fn normalize_branch_subpath(branch: &str, subpath: &str) -> AppResult<(String, String)> {
    let branch = branch.trim();
    if branch.chars().count() > 100 {
        return Err(AppError::invalid("分支名称最多 100 个字符"));
    }
    if branch
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
        || branch.split('/').any(|part| part == ".." || part == ".")
    {
        return Err(AppError::invalid("分支名称包含无效字符"));
    }
    let branch = branch.trim_matches('/').to_string();
    let subpath = subpath.trim().replace('\\', "/");
    if subpath.chars().count() > 400 {
        return Err(AppError::invalid("子目录最多 400 个字符"));
    }
    let mut parts: Vec<String> = Vec::new();
    for part in subpath.split('/') {
        if part.is_empty() {
            continue;
        }
        if part == "." || part == ".." || part.chars().any(|c| c.is_control() || c == ':') {
            return Err(AppError::invalid("子目录包含无效路径"));
        }
        parts.push(part.to_string());
    }
    Ok((branch, parts.join("/")))
}

pub fn parse_github_url(raw: &str) -> AppResult<GithubRef> {
    let (host, segments) = parse_http_url(raw)?;
    if host != "github.com" && host != "www.github.com" {
        return Err(AppError::invalid(
            "仅支持 GitHub 仓库链接（https://github.com/owner/repo）",
        ));
    }
    if segments.len() < 2 {
        return Err(AppError::invalid(
            "GitHub 链接格式应为 https://github.com/owner/repo",
        ));
    }
    let owner = segments[0].clone();
    let mut repo = segments[1].clone();
    if repo.to_ascii_lowercase().ends_with(".git") {
        let cut = repo.len() - 4;
        repo.truncate(cut);
    }
    if !valid_github_part(&owner) || !valid_github_part(&repo) {
        return Err(AppError::invalid("GitHub 仓库的 owner 或 repo 名称无效"));
    }
    let mut branch = String::new();
    let mut subpath = String::new();
    if segments.len() > 2 {
        let mode = segments[2].to_ascii_lowercase();
        if mode == "tree" && segments.len() >= 4 {
            branch = segments[3].clone();
            subpath = segments[4..].join("/");
        } else if mode == "blob"
            && segments.len() >= 5
            && segments
                .last()
                .map(|part| part.eq_ignore_ascii_case("SKILL.md"))
                .unwrap_or(false)
        {
            branch = segments[3].clone();
            subpath = segments[4..segments.len() - 1].join("/");
        } else {
            return Err(AppError::invalid(
                "仅支持仓库地址、/tree/<分支>/<子目录> 或指向 SKILL.md 的 /blob/<分支>/…/SKILL.md 链接",
            ));
        }
    }
    let (branch, subpath) = normalize_branch_subpath(&branch, &subpath)?;
    Ok(GithubRef {
        url: format!("https://github.com/{owner}/{repo}"),
        owner,
        repo,
        branch,
        subpath,
    })
}

/// Converts a user-entered official link into the canonical source columns persisted in SQLite.
pub fn resolve_source_fields(
    raw: &str,
    branch_hint: Option<&str>,
    subpath_hint: Option<&str>,
) -> AppResult<SourceFields> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(SourceFields::default());
    }
    let (host, _) = parse_http_url(trimmed)?;
    if host == "github.com" || host == "www.github.com" {
        let gh = parse_github_url(trimmed)?;
        let (branch, subpath) = if !gh.branch.is_empty() {
            (gh.branch.clone(), gh.subpath.clone())
        } else {
            normalize_branch_subpath(branch_hint.unwrap_or(""), subpath_hint.unwrap_or(""))?
        };
        return Ok(SourceFields {
            repo: format!("{}/{}", gh.owner, gh.repo),
            url: gh.url,
            owner: gh.owner,
            repo_slug: gh.repo,
            branch,
            subpath,
        });
    }
    Ok(SourceFields {
        repo: trimmed.to_string(),
        url: trimmed.to_string(),
        ..SourceFields::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_github_repo_and_tree_links() {
        let repo = parse_github_url("https://github.com/acme/skills").unwrap();
        assert_eq!(repo.owner, "acme");
        assert_eq!(repo.repo, "skills");
        assert!(repo.branch.is_empty());
        assert_eq!(repo.url, "https://github.com/acme/skills");

        let tree = parse_github_url("github.com/acme/skills/tree/main/packs/demo/").unwrap();
        assert_eq!(tree.owner, "acme");
        assert_eq!(tree.repo, "skills");
        assert_eq!(tree.branch, "main");
        assert_eq!(tree.subpath, "packs/demo");

        let git = parse_github_url("https://www.github.com/acme/skills.git/?tab=readme").unwrap();
        assert_eq!(git.repo, "skills");
        assert_eq!(git.url, "https://github.com/acme/skills");

        let blob =
            parse_github_url("https://github.com/acme/skills/blob/main/skills/demo/SKILL.md")
                .unwrap();
        assert_eq!(blob.owner, "acme");
        assert_eq!(blob.branch, "main");
        assert_eq!(blob.subpath, "skills/demo");

        let root_blob = parse_github_url("https://github.com/acme/demo/blob/dev/SKILL.md").unwrap();
        assert_eq!(root_blob.branch, "dev");
        assert!(root_blob.subpath.is_empty());
    }

    #[test]
    fn rejects_non_github_and_bad_paths() {
        assert!(parse_github_url("https://example.com/acme/skills").is_err());
        assert!(parse_github_url("https://github.com/acme").is_err());
        assert!(parse_github_url("https://github.com/acme/skills/blob/main/x.md").is_err());
        assert!(parse_github_url("https://github.com/acme/skills/blob/main/README.md").is_err());
        assert!(parse_github_url("https://github.com/acme/skills/tree/main/../etc").is_err());
        assert!(parse_github_url("https://user@github.com/acme/skills").is_err());
        assert!(parse_github_url("ftp://github.com/acme/skills").is_err());
    }

    #[test]
    fn resolves_source_fields_for_github_and_plain_links() {
        let gh = resolve_source_fields(
            "https://github.com/acme/skills",
            Some("dev"),
            Some("packs\\demo"),
        )
        .unwrap();
        assert_eq!(gh.repo, "acme/skills");
        assert_eq!(gh.owner, "acme");
        assert_eq!(gh.repo_slug, "skills");
        assert_eq!(gh.branch, "dev");
        assert_eq!(gh.subpath, "packs/demo");

        let tree = resolve_source_fields(
            "https://github.com/acme/skills/tree/main/packs/demo",
            Some("ignored"),
            Some("ignored"),
        )
        .unwrap();
        assert_eq!(tree.branch, "main");
        assert_eq!(tree.subpath, "packs/demo");

        let plain = resolve_source_fields("https://example.com/docs/skill", None, None).unwrap();
        assert_eq!(plain.url, "https://example.com/docs/skill");
        assert_eq!(plain.repo, "https://example.com/docs/skill");
        assert!(plain.owner.is_empty());

        assert!(resolve_source_fields("", None, None)
            .unwrap()
            .url
            .is_empty());
    }
}
