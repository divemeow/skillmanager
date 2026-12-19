use std::path::{Component, Path, PathBuf};

use crate::error::{codes, AppError, AppResult};

#[derive(Debug, Clone)]
pub struct Workspace {
    pub root: PathBuf,
    pub packs_dir: PathBuf,
}

pub fn simplify_path(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    if let Some(rest) = raw.strip_prefix("//?/UNC/") {
        return format!("//{rest}");
    }
    if let Some(rest) = raw.strip_prefix("//?/") {
        return rest.to_string();
    }
    raw
}

fn lexical_absolute(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let mut out = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Canonical key used only for containment comparisons (never for display or file I/O).
pub fn norm_key(path: &Path) -> String {
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| lexical_absolute(path));
    let mut key = simplify_path(&resolved);
    while key.len() > 1 && key.ends_with('/') {
        key.pop();
    }
    if cfg!(windows) {
        key = key.to_lowercase();
    }
    key
}

pub fn same_path(a: &Path, b: &Path) -> bool {
    norm_key(a) == norm_key(b)
}

/// Component-aware containment check, case-insensitive on Windows.
pub fn is_under(child: &Path, parent: &Path) -> bool {
    let child_key = norm_key(child);
    let parent_key = norm_key(parent);
    child_key == parent_key || child_key.starts_with(&format!("{parent_key}/"))
}

pub fn canonical_dir(path: &Path) -> AppResult<PathBuf> {
    let canonical = std::fs::canonicalize(path).map_err(|_| {
        AppError::workspace(format!("目录不存在或无法访问：{}", simplify_path(path)))
    })?;
    if !canonical.is_dir() {
        return Err(AppError::workspace(format!(
            "不是目录：{}",
            simplify_path(path)
        )));
    }
    Ok(canonical)
}

pub fn validate_workspace(input: &str) -> AppResult<Workspace> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(AppError::invalid("workspace 路径不能为空"));
    }
    let raw = Path::new(trimmed);
    if !raw.is_absolute() {
        return Err(AppError::invalid("workspace 必须是绝对路径"));
    }
    let root = canonical_dir(raw)?;
    let packs_dir = canonical_dir(&root.join("vault").join("_packs"))
        .map_err(|_| AppError::workspace("所选目录不包含 vault/_packs"))?;
    Ok(Workspace { root, packs_dir })
}

pub fn validate_mount_name(name: &str) -> AppResult<()> {
    let invalid = || {
        AppError::new(
            codes::INVALID_MOUNT_NAME,
            format!("非法的挂载名称：{name:?}"),
        )
    };
    if name.is_empty() || name.chars().count() > 120 {
        return Err(invalid());
    }
    if name != name.trim() || name.ends_with('.') || name == "." || name == ".." {
        return Err(invalid());
    }
    if name.chars().any(|c| {
        c.is_control()
            || matches!(
                c,
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '&' | '%' | '!' | '^'
            )
    }) {
        return Err(invalid());
    }
    let stem = name.split('.').next().unwrap_or(name).to_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit()
            && stem.as_bytes()[3] != b'0');
    if reserved {
        return Err(invalid());
    }
    Ok(())
}

pub fn escape_like(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

pub fn quote_fts(input: &str) -> String {
    format!("\"{}\"", input.replace('"', "\"\""))
}

pub fn unix_rel(path: &Path, base: &Path) -> String {
    path.strip_prefix(base)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Resolve a relative path inside `root`, rejecting absolute paths, `..`, and symlink escapes.
pub fn resolve_within(root: &Path, relative: &str) -> AppResult<PathBuf> {
    let rel = Path::new(relative);
    if rel.is_absolute()
        || rel.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(AppError::path_escape("路径包含非法的父级或绝对组件"));
    }
    let candidate = root.join(rel);
    let canonical = std::fs::canonicalize(&candidate)?;
    if !is_under(&canonical, root) {
        return Err(AppError::path_escape("解析后的路径越过了允许的根目录"));
    }
    Ok(canonical)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mount_name_rejects_traversal_and_reserved_names() {
        for bad in [
            "", "..", ".", "a/b", "a\\b", "CON", "nul.txt", "COM1", "LPT9", "name.", " name",
            "a&b", "a|b", "a:b", "foo*", "a\nb",
        ] {
            assert!(validate_mount_name(bad).is_err(), "should reject {bad:?}");
        }
        for good in ["my-skill", "数据分析", "skill_2.0", "com10", "console"] {
            assert!(validate_mount_name(good).is_ok(), "should accept {good:?}");
        }
    }

    #[test]
    fn resolve_within_rejects_traversal() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::create_dir(root.join("ok")).unwrap();
        std::fs::write(root.join("ok").join("SKILL.md"), "hello").unwrap();
        assert!(resolve_within(&root, "ok/SKILL.md").is_ok());
        assert!(resolve_within(&root, "../outside").is_err());
        assert!(resolve_within(&root, "ok/../../outside").is_err());
        let abs = root.join("ok").join("SKILL.md");
        assert!(resolve_within(&root, abs.to_str().unwrap()).is_err());
    }

    #[test]
    fn under_check_is_component_aware() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let child = root.join("vault").join("_packs").join("p");
        std::fs::create_dir_all(&child).unwrap();
        let sibling = root.join("vault").join("_packs_evil");
        std::fs::create_dir_all(&sibling).unwrap();
        assert!(is_under(&child, &root.join("vault").join("_packs")));
        assert!(!is_under(&sibling, &root.join("vault").join("_packs")));
    }

    #[test]
    fn like_escaping() {
        assert_eq!(escape_like("50%_a\\b"), "50\\%\\_a\\\\b");
    }
}
