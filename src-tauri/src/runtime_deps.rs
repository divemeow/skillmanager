use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use once_cell::sync::Lazy;
use regex::Regex;

use crate::models::ExternalDependency;

#[derive(Debug, Clone)]
pub struct CuratedDep {
    pub slug: &'static str,
    pub kind: &'static str,
    pub name: &'static str,
    pub why: &'static str,
}

/// Human-verified runtime dependencies carried over from V0.1.8 `deps.py::EXT`.
const EXT: &[CuratedDep] = &[
    CuratedDep {
        slug: "docx",
        kind: "pip",
        name: "python-docx",
        why: "读写 .docx 正文、表格、样式",
    },
    CuratedDep {
        slug: "pptx",
        kind: "pip",
        name: "python-pptx",
        why: "生成与修改 .pptx",
    },
    CuratedDep {
        slug: "xlsx",
        kind: "pip",
        name: "openpyxl",
        why: "公式、透视表、图表",
    },
    CuratedDep {
        slug: "pdf",
        kind: "pip",
        name: "pypdf",
        why: "拆合 PDF、提取文本",
    },
    CuratedDep {
        slug: "pdf",
        kind: "pip",
        name: "pdf2image",
        why: "页面转图（需 poppler）",
    },
    CuratedDep {
        slug: "pdf",
        kind: "pip",
        name: "pytesseract",
        why: "扫描件 OCR（需 tesseract）",
    },
    CuratedDep {
        slug: "pdf",
        kind: "bin",
        name: "tesseract",
        why: "OCR 引擎本体",
    },
    CuratedDep {
        slug: "graphify",
        kind: "pip",
        name: "graphifyy",
        why: "知识图谱构建",
    },
    CuratedDep {
        slug: "cangjie-skill",
        kind: "pip",
        name: "pyyaml",
        why: "解析技能配置",
    },
    CuratedDep {
        slug: "notebooklm-skill",
        kind: "pip",
        name: "patchright",
        why: "驱动 Chrome 登录态",
    },
    CuratedDep {
        slug: "notebooklm-skill",
        kind: "pip",
        name: "python-dotenv",
        why: "读 .env 里的凭据",
    },
    CuratedDep {
        slug: "notebooklm-skill",
        kind: "browser",
        name: "chromium",
        why: "patchright 要能开出浏览器",
    },
    CuratedDep {
        slug: "find-skills",
        kind: "bin",
        name: "npx",
        why: "靠 npx skills 检索与安装",
    },
    CuratedDep {
        slug: "agent-browser",
        kind: "bin",
        name: "agent-browser",
        why: "浏览器自动化 CLI 本体",
    },
    CuratedDep {
        slug: "bb-browser",
        kind: "bin",
        name: "bb-browser",
        why: "带登录态的抓取 CLI",
    },
    CuratedDep {
        slug: "hyperframes",
        kind: "bin",
        name: "npx",
        why: "npx hyperframes 出片",
    },
    CuratedDep {
        slug: "obsidian-skills",
        kind: "bin",
        name: "defuddle",
        why: "网页转 Markdown",
    },
    CuratedDep {
        slug: "obsidian-skills",
        kind: "bin",
        name: "knap",
        why: "笔记整理 CLI（Node 20+）",
    },
    CuratedDep {
        slug: "obsidian-skills",
        kind: "bin",
        name: "ob",
        why: "obsidian-headless 的命令名，Node 22+",
    },
    CuratedDep {
        slug: "baoyu-skills",
        kind: "bin",
        name: "bun",
        why: "脚本用 Bun 跑",
    },
    CuratedDep {
        slug: "archify",
        kind: "bin",
        name: "node",
        why: "包内自带 archify.mjs",
    },
    CuratedDep {
        slug: "remotion-best-practices",
        kind: "bin",
        name: "node",
        why: "Remotion 是 Node 项目",
    },
    CuratedDep {
        slug: "remotion-best-practices",
        kind: "bin",
        name: "npx",
        why: "拉 remotion 与 Chromium",
    },
    CuratedDep {
        slug: "webapp-testing",
        kind: "pip",
        name: "playwright",
        why: "官方要求写 Python Playwright 脚本",
    },
    CuratedDep {
        slug: "webapp-testing",
        kind: "browser",
        name: "chromium",
        why: "要真的开出浏览器",
    },
    CuratedDep {
        slug: "teardown",
        kind: "bin",
        name: "playwright",
        why: "官方步骤：npm install && npx playwright install chromium",
    },
    CuratedDep {
        slug: "teardown",
        kind: "browser",
        name: "chromium",
        why: "浏览器本体",
    },
    CuratedDep {
        slug: "anatomy",
        kind: "bin",
        name: "node",
        why: "Node 20 + Chrome",
    },
    CuratedDep {
        slug: "understand-anything",
        kind: "bin",
        name: "pnpm",
        why: "构建依赖",
    },
    CuratedDep {
        slug: "scientific-agent-skills",
        kind: "py",
        name: "3.10",
        why: "科学计算栈要求 Python 3.10+",
    },
    CuratedDep {
        slug: "auto-empirical-research-skills",
        kind: "pip",
        name: "pandas",
        why: "数据整理",
    },
    CuratedDep {
        slug: "auto-empirical-research-skills",
        kind: "pip",
        name: "statsmodels",
        why: "计量模型",
    },
    CuratedDep {
        slug: "auto-empirical-research-skills",
        kind: "pip",
        name: "linearmodels",
        why: "面板与 IV",
    },
    CuratedDep {
        slug: "aris",
        kind: "bin",
        name: "pdflatex",
        why: "论文编译（LaTeX）",
    },
    CuratedDep {
        slug: "microsoft-foundry",
        kind: "acct",
        name: "Azure 订阅",
        why: "需要登录 Foundry 项目",
    },
    CuratedDep {
        slug: "reddit-automation",
        kind: "acct",
        name: "Reddit 账号/API",
        why: "发帖与读帖凭据",
    },
    CuratedDep {
        slug: "last30days",
        kind: "acct",
        name: "搜索 API key",
        why: "跨平台近 30 天检索",
    },
    CuratedDep {
        slug: "caveman",
        kind: "bin",
        name: "caveman",
        why: "官方安装脚本装出来的 CLI",
    },
    CuratedDep {
        slug: "ui-ux-pro-max",
        kind: "py",
        name: "3",
        why: "只用标准库",
    },
    CuratedDep {
        slug: "awesome-claude-skills",
        kind: "acct",
        name: "Composio 账号",
        why: "832 个 automation 技能靠 Rube MCP",
    },
    CuratedDep {
        slug: "azure-skills",
        kind: "acct",
        name: "Azure 账号",
        why: "部署/诊断类技能要登录 Azure",
    },
    CuratedDep {
        slug: "azure-skills",
        kind: "bin",
        name: "azd",
        why: "Azure Developer CLI",
    },
    CuratedDep {
        slug: "anthropics-skills",
        kind: "acct",
        name: "Anthropic API key",
        why: "claude-api 技能直调 API 时需要",
    },
    CuratedDep {
        slug: "stitch-skills",
        kind: "acct",
        name: "Google Stitch API key / MCP 接入",
        why: "技能通过 Stitch MCP 工作",
    },
    CuratedDep {
        slug: "mobile-mcp",
        kind: "bin",
        name: "npx",
        why: "npx @mobile-next/mobile-mcp 启动服务器",
    },
    CuratedDep {
        slug: "mobile-mcp",
        kind: "acct",
        name: "已接入的 mobile-mcp 与在线设备",
        why: "需把 MCP 服务器配进智能体并连上真机",
    },
    CuratedDep {
        slug: "skillspector",
        kind: "bin",
        name: "skillspector",
        why: "NVIDIA SkillSpector CLI",
    },
    CuratedDep {
        slug: "remotion-skills",
        kind: "bin",
        name: "node",
        why: "Remotion 是 Node 项目",
    },
    CuratedDep {
        slug: "remotion-skills",
        kind: "bin",
        name: "npx",
        why: "拉 remotion 与渲染",
    },
    CuratedDep {
        slug: "gencraft-skills",
        kind: "bin",
        name: "runcomfy",
        why: "RunComfy CLI 路由生成模型",
    },
];

fn official_url(kind: &str, name: &str) -> &'static str {
    match (kind, name) {
        ("pip", _) => "",
        ("bin", "node") | ("bin", "npx") => "https://nodejs.org/",
        ("bin", "bun") => "https://bun.sh/",
        ("bin", "pnpm") => "https://pnpm.io/installation",
        ("bin", "tesseract") => "https://github.com/UB-Mannheim/tesseract/wiki",
        ("bin", "pdflatex") => "https://miktex.org/download",
        ("bin", "playwright") => "https://playwright.dev/docs/intro",
        ("bin", "agent-browser") => "https://github.com/vercel-labs/agent-browser",
        ("bin", "defuddle") => "https://github.com/kepano/defuddle",
        ("bin", "azd") => {
            "https://learn.microsoft.com/azure/developer/azure-developer-cli/install-azd"
        }
        ("bin", "caveman") => "https://github.com/JuliusBrussee/caveman",
        ("bin", "skillspector") => "https://github.com/NVIDIA/SkillSpector",
        ("browser", "chromium") => "https://www.google.com/chrome/",
        ("py", _) => "https://www.python.org/downloads/",
        ("acct", "Azure 订阅") | ("acct", "Azure 账号") => "https://portal.azure.com/",
        ("acct", "Reddit 账号/API") => "https://www.reddit.com/prefs/apps",
        ("acct", "Composio 账号") => "https://composio.dev/",
        ("acct", "Anthropic API key") => "https://console.anthropic.com/",
        ("acct", "Google Stitch API key / MCP 接入") => "https://stitch.withgoogle.com/",
        ("acct", "已接入的 mobile-mcp 与在线设备") => {
            "https://github.com/mobile-next/mobile-mcp"
        }
        _ => "",
    }
}

fn install_command(kind: &str, name: &str) -> String {
    match kind {
        "pip" => format!("pip install {name}"),
        "npm" => format!("npm install -g {name}"),
        "browser" => "npx playwright install chromium".to_string(),
        "py" => format!("安装 Python {name}+ 并加入 PATH"),
        "bin" => match name {
            "node" | "npx" => "从 nodejs.org 安装 Node.js LTS（含 npm/npx）".to_string(),
            "bun" => "powershell -c \"irm bun.sh/install.ps1 | iex\"".to_string(),
            "pnpm" => "npm install -g pnpm".to_string(),
            "playwright" => {
                "npm install -g playwright && npx playwright install chromium".to_string()
            }
            "azd" => "winget install Microsoft.Azd".to_string(),
            "tesseract" => "winget install UB-Mannheim.TesseractOCR".to_string(),
            "pdflatex" => "winget install MiKTeX.MiKTeX".to_string(),
            _ => format!("安装 {name} 并确保其在 PATH 中"),
        },
        _ => String::new(),
    }
}

fn resolve_url(kind: &str, name: &str) -> String {
    let known = official_url(kind, name);
    if !known.is_empty() {
        return known.to_string();
    }
    match kind {
        "pip" => format!("https://pypi.org/project/{name}/"),
        "npm" => format!("https://www.npmjs.com/package/{name}"),
        _ => String::new(),
    }
}

#[derive(Debug, Clone)]
pub struct DepResult {
    pub state: String,
    pub location: String,
    pub version: String,
    pub detail: String,
}

impl DepResult {
    fn ok(location: String, version: String, detail: impl Into<String>) -> Self {
        Self {
            state: "ok".into(),
            location,
            version,
            detail: detail.into(),
        }
    }
    fn missing(detail: impl Into<String>) -> Self {
        Self {
            state: "missing".into(),
            location: String::new(),
            version: String::new(),
            detail: detail.into(),
        }
    }
}

#[derive(Clone)]
struct CacheEntry {
    at: Instant,
    result: DepResult,
}

static CACHE: Lazy<Mutex<HashMap<String, CacheEntry>>> = Lazy::new(|| Mutex::new(HashMap::new()));

pub fn clear_cache() {
    if let Ok(mut cache) = CACHE.lock() {
        cache.clear();
    }
}

fn hidden_command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

fn run_with_timeout(program: &Path, args: &[&str], timeout: Duration) -> Option<String> {
    let mut child = hidden_command(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let output = child.wait_with_output().ok()?;
                return Some(String::from_utf8_lossy(&output.stdout).to_string());
            }
            Ok(None) => {
                if started.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => return None,
        }
    }
}

fn env_path_dir(key: &str) -> Option<PathBuf> {
    std::env::var_os(key).map(PathBuf::from)
}

fn bin_search_dirs(workspace_root: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(path_var) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path_var));
    }
    if let Some(root) = workspace_root {
        for sub in [
            "_deps/bin",
            "_deps/node",
            "_deps/npm",
            "_deps/python/Scripts",
            "_deps/tex/bin/windows",
        ] {
            dirs.push(root.join(sub));
        }
    }
    if let Some(appdata) = env_path_dir("APPDATA") {
        dirs.push(appdata.join("npm"));
    }
    if let Some(home) = dirs_home() {
        dirs.push(home.join(".bun").join("bin"));
    }
    dirs
}

fn dirs_home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
}

fn candidate_extensions() -> Vec<String> {
    let mut exts = vec![String::new()];
    let pathext = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string());
    for ext in pathext.split(';').filter(|e| !e.trim().is_empty()) {
        exts.push(ext.trim().to_ascii_lowercase());
    }
    exts
}

fn find_bin_in_dirs(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    if name.contains('/') || name.contains('\\') || name.contains("..") {
        return None;
    }
    let has_ext = Path::new(name).extension().is_some();
    let exts = if has_ext {
        vec![String::new()]
    } else {
        candidate_extensions()
    };
    for dir in dirs {
        for ext in &exts {
            let candidate = dir.join(format!("{name}{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn python_interpreters(workspace_root: Option<&Path>) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    let mut push = |path: PathBuf| {
        if path.is_file() && !found.iter().any(|p| p == &path) {
            found.push(path);
        }
    };
    if let Some(root) = workspace_root {
        push(root.join("_deps").join("runtime").join("python.exe"));
    }
    let path_dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|v| std::env::split_paths(&v).collect())
        .unwrap_or_default();
    for name in ["python.exe", "python3.exe", "python"] {
        if let Some(p) = find_bin_in_dirs(name, &path_dirs) {
            push(p);
        }
    }
    if let Some(local) = env_path_dir("LOCALAPPDATA") {
        let base = local.join("Programs").join("Python");
        if let Ok(entries) = std::fs::read_dir(&base) {
            let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            dirs.sort();
            dirs.reverse();
            for dir in dirs {
                push(dir.join("python.exe"));
            }
        }
    }
    found
}

fn detect_pip(name: &str, workspace_root: Option<&Path>) -> DepResult {
    let interpreters = python_interpreters(workspace_root);
    if interpreters.is_empty() {
        return DepResult::missing(
            "未检测到 Python 解释器（系统 PATH 或旧版 _deps/runtime 中均不存在）",
        );
    }
    let script = "import importlib.metadata as m, sys\ntry:\n d=m.distribution(sys.argv[1]); print('OK'); print(d.version); print(d.locate_file(''))\nexcept Exception:\n print('NO')";
    for interpreter in interpreters {
        let Some(output) =
            run_with_timeout(&interpreter, &["-c", script, name], Duration::from_secs(5))
        else {
            continue;
        };
        let mut lines = output.lines();
        if lines.next().map(str::trim) == Some("OK") {
            let version = lines.next().unwrap_or("").trim().to_string();
            let location = lines.next().unwrap_or("").trim().to_string();
            return DepResult::ok(
                location,
                version,
                format!("由 {} 提供", interpreter.display()),
            );
        }
    }
    DepResult::missing("已检测到 Python，但未安装该包")
}

fn parse_python_version(text: &str) -> Option<(u32, u32)> {
    let re = Regex::new(r"Python\s+(\d+)\.(\d+)").ok()?;
    let caps = re.captures(text)?;
    Some((caps[1].parse().ok()?, caps[2].parse().ok()?))
}

fn detect_python_requirement(required: &str, workspace_root: Option<&Path>) -> DepResult {
    let interpreters = python_interpreters(workspace_root);
    if interpreters.is_empty() {
        return DepResult::missing("未检测到 Python 解释器");
    }
    let want: (u32, u32) = {
        let mut parts = required.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
        (parts.next().unwrap_or(3), parts.next().unwrap_or(0))
    };
    let mut newest: Option<((u32, u32), PathBuf, String)> = None;
    for interpreter in interpreters {
        let Some(output) = run_with_timeout(&interpreter, &["--version"], Duration::from_secs(5))
            .or_else(|| run_with_timeout(&interpreter, &["-V"], Duration::from_secs(5)))
        else {
            continue;
        };
        let Some(version) = parse_python_version(&output) else {
            continue;
        };
        if newest
            .as_ref()
            .map(|(v, _, _)| version > *v)
            .unwrap_or(true)
        {
            newest = Some((version, interpreter.clone(), output.trim().to_string()));
        }
        if version >= want {
            return DepResult::ok(
                interpreter.to_string_lossy().to_string(),
                format!("{}.{}", version.0, version.1),
                output.trim().to_string(),
            );
        }
    }
    match newest {
        Some((version, path, _)) => DepResult {
            state: "missing".into(),
            location: path.to_string_lossy().to_string(),
            version: format!("{}.{}", version.0, version.1),
            detail: format!(
                "当前 Python {}.{} 低于要求的 {required}",
                version.0, version.1
            ),
        },
        None => DepResult::missing("检测到 Python 路径但无法获取版本"),
    }
}

fn detect_bin(name: &str, workspace_root: Option<&Path>) -> DepResult {
    let dirs = bin_search_dirs(workspace_root);
    match find_bin_in_dirs(name, &dirs) {
        Some(path) => {
            let detail = if let Some(root) = workspace_root {
                if crate::paths::is_under(&path, root) {
                    "位于旧版 _deps 目录（本机已存在）"
                } else {
                    "位于系统 PATH（本机已存在）"
                }
            } else {
                "位于系统 PATH（本机已存在）"
            };
            DepResult::ok(path.to_string_lossy().to_string(), String::new(), detail)
        }
        None => DepResult::missing("PATH 与旧版 _deps 目录中均未找到"),
    }
}

fn detect_npm_package(name: &str, workspace_root: Option<&Path>) -> DepResult {
    let mut bases: Vec<PathBuf> = Vec::new();
    if let Some(appdata) = env_path_dir("APPDATA") {
        bases.push(appdata.join("npm").join("node_modules"));
    }
    if let Some(root) = workspace_root {
        bases.push(root.join("_deps").join("npm").join("node_modules"));
    }
    for base in bases {
        let candidate = base.join(name.replace('/', std::path::MAIN_SEPARATOR_STR));
        if candidate.is_dir() {
            return DepResult::ok(
                candidate.to_string_lossy().to_string(),
                String::new(),
                "全局 npm 包已存在",
            );
        }
    }
    DepResult::missing("全局 npm 包目录中未找到")
}

fn find_browser_executable(workspace_root: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(pf) = env_path_dir("ProgramFiles") {
        candidates.push(pf.join("Google/Chrome/Application/chrome.exe"));
        candidates.push(pf.join("Microsoft/Edge/Application/msedge.exe"));
    }
    if let Some(pf86) = env_path_dir("ProgramFiles(x86)") {
        candidates.push(pf86.join("Google/Chrome/Application/chrome.exe"));
        candidates.push(pf86.join("Microsoft/Edge/Application/msedge.exe"));
    }
    if let Some(local) = env_path_dir("LOCALAPPDATA") {
        candidates.push(local.join("Google/Chrome/Application/chrome.exe"));
    }
    if let Some(root) = workspace_root {
        let browsers = root.join("_deps").join("browsers");
        if let Ok(entries) = std::fs::read_dir(&browsers) {
            for entry in entries.flatten() {
                let family = entry.path();
                if let Ok(subs) = std::fs::read_dir(&family) {
                    for sub in subs.flatten() {
                        let dir = sub.path();
                        for rel in [
                            "chrome-win/chrome.exe",
                            "chrome-win64/chrome.exe",
                            "chrome-win/headless_shell.exe",
                            "chrome-win64/headless_shell.exe",
                        ] {
                            candidates.push(dir.join(rel));
                        }
                    }
                }
            }
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn detect_browser(workspace_root: Option<&Path>) -> DepResult {
    match find_browser_executable(workspace_root) {
        Some(path) => DepResult::ok(
            path.to_string_lossy().to_string(),
            String::new(),
            "本机已安装浏览器/Chromium",
        ),
        None => DepResult::missing("未找到 Chrome/Edge 或旧版 _deps/browsers 中的 Chromium"),
    }
}

fn detect_uncached(kind: &str, name: &str, workspace_root: Option<&Path>) -> DepResult {
    match kind {
        "pip" => detect_pip(name, workspace_root),
        "npm" => detect_npm_package(name, workspace_root),
        "py" => detect_python_requirement(name, workspace_root),
        "bin" => detect_bin(name, workspace_root),
        "browser" => detect_browser(workspace_root),
        "acct" => DepResult {
            state: "needs_config".into(),
            location: String::new(),
            version: String::new(),
            detail: "需要账号、API Key 或平台配置，程序无法代查".into(),
        },
        _ => DepResult::missing("未知依赖类型"),
    }
}

fn detect_cached(kind: &str, name: &str, workspace_root: Option<&Path>) -> DepResult {
    let key = format!(
        "{kind}:{name}:{}",
        workspace_root
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default()
    );
    if let Ok(cache) = CACHE.lock() {
        if let Some(entry) = cache.get(&key) {
            if entry.at.elapsed() < Duration::from_secs(60) {
                return entry.result.clone();
            }
        }
    }
    let result = detect_uncached(kind, name, workspace_root);
    if let Ok(mut cache) = CACHE.lock() {
        cache.insert(
            key,
            CacheEntry {
                at: Instant::now(),
                result: result.clone(),
            },
        );
    }
    result
}

fn make_external(
    kind: &str,
    name: &str,
    why: &str,
    source: &str,
    workspace_root: Option<&Path>,
) -> ExternalDependency {
    let result = detect_cached(kind, name, workspace_root);
    ExternalDependency {
        kind: kind.to_string(),
        name: name.to_string(),
        why: why.to_string(),
        state: result.state,
        location: result.location,
        version: result.version,
        detail: result.detail,
        install_command: install_command(kind, name),
        official_url: resolve_url(kind, name),
        source: source.to_string(),
    }
}

fn mentioned_deps(bodies: &[String]) -> Vec<(&'static str, String)> {
    static PIP_RE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?i)\bpip3?\s+install\s+([A-Za-z0-9_.\-]+)").unwrap());
    static NPM_RE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)\bnpm\s+(?:install|i)\s+(?:-g\s+|--global\s+)?(@?[A-Za-z0-9_./\-]+)")
            .unwrap()
    });
    let text: String = bodies
        .iter()
        .take(40)
        .map(|body| body.chars().take(20000).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    let skip = [
        "install",
        "upgrade",
        "requirements.txt",
        "-r",
        "--upgrade",
        "the",
        "it",
        "this",
    ];
    let mut seen: HashSet<(String, String)> = HashSet::new();
    let mut out: Vec<(&'static str, String)> = Vec::new();
    for caps in PIP_RE.captures_iter(&text) {
        let raw = &caps[1];
        let name = raw.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        if name.len() < 2 || name.len() > 40 || skip.contains(&name.to_lowercase().as_str()) {
            continue;
        }
        if seen.insert(("pip".into(), name.to_lowercase())) {
            out.push(("pip", name.to_string()));
        }
    }
    for caps in NPM_RE.captures_iter(&text) {
        let raw = &caps[1];
        let name = raw.trim_end_matches(['.', ',', ';']);
        if name.len() < 2
            || name.len() > 60
            || name.starts_with('-')
            || skip.contains(&name.to_lowercase().as_str())
        {
            continue;
        }
        if seen.insert(("npm".into(), name.to_lowercase())) {
            out.push(("npm", name.to_string()));
        }
    }
    out
}

pub fn detect_for_pack(
    slug: &str,
    bodies: &[String],
    workspace_root: Option<&Path>,
) -> Vec<ExternalDependency> {
    let mut out: Vec<ExternalDependency> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for dep in EXT.iter().filter(|d| d.slug == slug) {
        let key = format!("{}:{}", dep.kind, dep.name.to_lowercase());
        if !seen.insert(key) {
            continue;
        }
        out.push(make_external(
            dep.kind,
            dep.name,
            dep.why,
            "required",
            workspace_root,
        ));
    }
    for (kind, name) in mentioned_deps(bodies) {
        let key = format!("{kind}:{}", name.to_lowercase());
        if !seen.insert(key) {
            continue;
        }
        out.push(make_external(
            kind,
            &name,
            "SKILL.md 中提到的安装命令（仅供参考）",
            "mentioned",
            workspace_root,
        ));
        if out.len() >= 24 {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_contains_curated_docx_and_hints() {
        assert!(EXT
            .iter()
            .any(|d| d.slug == "docx" && d.kind == "pip" && d.name == "python-docx"));
        assert_eq!(
            install_command("pip", "python-docx"),
            "pip install python-docx"
        );
        assert_eq!(
            resolve_url("pip", "python-docx"),
            "https://pypi.org/project/python-docx/"
        );
        assert!(resolve_url("bin", "node").contains("nodejs.org"));
        assert!(resolve_url("acct", "Azure 账号").contains("azure.com"));
    }

    #[test]
    fn missing_bin_and_account_states() {
        clear_cache();
        let missing = detect_uncached("bin", "definitely-no-such-binary-v11", None);
        assert_eq!(missing.state, "missing");
        let acct = detect_uncached("acct", "Azure 账号", None);
        assert_eq!(acct.state, "needs_config");
    }

    #[test]
    fn workspace_deps_paths_are_preferred_for_bins_and_python() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let legacy_python = root.join("_deps").join("runtime").join("python.exe");
        std::fs::create_dir_all(legacy_python.parent().unwrap()).unwrap();
        std::fs::write(&legacy_python, b"fixture").unwrap();

        let dirs = bin_search_dirs(Some(root));
        for expected in [
            root.join("_deps").join("bin"),
            root.join("_deps").join("node"),
            root.join("_deps").join("npm"),
            root.join("_deps").join("python").join("Scripts"),
            root.join("_deps").join("tex").join("bin").join("windows"),
        ] {
            assert!(dirs.contains(&expected), "missing {}", expected.display());
        }
        let interpreters = python_interpreters(Some(root));
        assert_eq!(interpreters.first(), Some(&legacy_python));
        // Without a workspace, the legacy _deps path is never invented.
        let plain = python_interpreters(None);
        assert!(!plain.contains(&legacy_python));
    }

    #[test]
    fn mentioned_dependencies_are_extracted_and_deduped() {
        let bodies = vec![
            "Install with `pip install statsmodels` and `npm install -g @playwright/mcp`."
                .to_string(),
            "Then run pip install statsmodels again.".to_string(),
        ];
        let found = mentioned_deps(&bodies);
        assert!(found.iter().any(|(k, n)| *k == "pip" && n == "statsmodels"));
        assert!(found
            .iter()
            .any(|(k, n)| *k == "npm" && n == "@playwright/mcp"));
        assert_eq!(found.iter().filter(|(_, n)| n == "statsmodels").count(), 1);
    }

    #[test]
    fn detect_for_pack_keeps_required_before_mentioned() {
        clear_cache();
        let deps = detect_for_pack(
            "docx",
            &["pip install statsmodels\npip install python-docx".to_string()],
            None,
        );
        assert_eq!(deps[0].name, "python-docx");
        assert_eq!(deps[0].source, "required");
        // python-docx is also mentioned but must not be duplicated.
        assert_eq!(deps.iter().filter(|d| d.name == "python-docx").count(), 1);
        assert!(deps
            .iter()
            .any(|d| d.name == "statsmodels" && d.source == "mentioned"));
    }
}
