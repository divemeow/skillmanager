use serde::Deserialize;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

use crate::db;
use crate::error::{codes, AppError, AppResult};
use crate::legacy::import_legacy;
use crate::models::{
    BatchResult, Bootstrap, ClearResult, ListQuery, PackDetail, PackListResponse, ScanStarted,
    SkillDocument, SkillListResponse, StartupMetrics, StartupReport, SummaryResult, ToggleResult,
};
use crate::mounts;
use crate::state::{report_ui_ready as write_ready, start_scan, AppState, CoreState, ScanMode};
use crate::watcher;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackDetailInput {
    pub slug: String,
    pub agent_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillDocInput {
    pub skill_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToggleInput {
    pub pack_slug: String,
    pub agent_id: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchInput {
    pub packs: Vec<String>,
    pub agent_id: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearInput {
    pub agent_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceInput {
    pub path: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SummaryInput {
    pub pack_slug: String,
    pub summary: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UrlInput {
    pub url: String,
}

#[tauri::command]
pub fn bootstrap(state: State<'_, AppState>) -> AppResult<Bootstrap> {
    let core = state.inner.core.lock();
    core.build_bootstrap(env!("CARGO_PKG_VERSION"))
}

#[tauri::command]
pub fn list_packs(state: State<'_, AppState>, input: ListQuery) -> AppResult<PackListResponse> {
    let core = state.inner.core.lock();
    db::list_packs(&core.db, &input, &core.agents)
}

#[tauri::command]
pub fn list_skills(state: State<'_, AppState>, input: ListQuery) -> AppResult<SkillListResponse> {
    let core = state.inner.core.lock();
    db::list_skills(&core.db, &input, &core.agents)
}

#[tauri::command]
pub fn get_pack_detail(
    state: State<'_, AppState>,
    input: PackDetailInput,
) -> AppResult<PackDetail> {
    let core = state.inner.core.lock();
    db::get_pack_detail(&core.db, &input.slug, &input.agent_id, &core.agents)
}

#[tauri::command]
pub fn get_skill_document(
    state: State<'_, AppState>,
    input: SkillDocInput,
) -> AppResult<SkillDocument> {
    let core = state.inner.core.lock();
    db::get_skill_document(&core.db, &input.skill_id)
}

#[tauri::command]
pub fn set_pack_enabled(state: State<'_, AppState>, input: ToggleInput) -> AppResult<ToggleResult> {
    let mut core = state.inner.core.lock();
    let Some(ws) = core.workspace.clone() else {
        return Err(AppError::workspace("尚未配置技能库 workspace"));
    };
    let CoreState { db, agents, .. } = &mut *core;
    mounts::set_pack_enabled(
        db,
        agents,
        &ws.packs_dir,
        &input.pack_slug,
        &input.agent_id,
        input.enabled,
    )
}

#[tauri::command]
pub fn batch_set_enabled(state: State<'_, AppState>, input: BatchInput) -> AppResult<BatchResult> {
    let mut core = state.inner.core.lock();
    let Some(ws) = core.workspace.clone() else {
        return Err(AppError::workspace("尚未配置技能库 workspace"));
    };
    let CoreState { db, agents, .. } = &mut *core;
    mounts::batch_set_enabled(
        db,
        agents,
        &ws.packs_dir,
        &input.packs,
        &input.agent_id,
        input.enabled,
    )
}

#[tauri::command]
pub fn clear_agent(state: State<'_, AppState>, input: ClearInput) -> AppResult<ClearResult> {
    let mut core = state.inner.core.lock();
    let Some(ws) = core.workspace.clone() else {
        return Err(AppError::workspace("尚未配置技能库 workspace"));
    };
    let CoreState { db, agents, .. } = &mut *core;
    mounts::clear_agent(db, agents, &ws.packs_dir, &input.agent_id)
}

#[tauri::command]
pub fn rescan_vault(app: AppHandle, state: State<'_, AppState>) -> AppResult<ScanStarted> {
    let started = start_scan(app, state.inner.clone(), ScanMode::Full)?;
    if !started {
        return Err(AppError::new(codes::SCAN_RUNNING, "已有扫描任务正在进行"));
    }
    Ok(ScanStarted { started: true })
}

#[tauri::command]
pub fn set_workspace(
    app: AppHandle,
    state: State<'_, AppState>,
    input: WorkspaceInput,
) -> AppResult<Bootstrap> {
    let workspace = crate::paths::validate_workspace(&input.path)?;
    if state
        .inner
        .scan_lock
        .compare_exchange(
            false,
            true,
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
        )
        .is_err()
    {
        return Err(AppError::new(
            codes::SCAN_RUNNING,
            "扫描进行中，请等待完成后再切换技能库",
        ));
    }

    let setup_result: AppResult<()> = (|| {
        let mut core = state.inner.core.lock();
        db::meta_set(
            &core.db,
            "workspace",
            &crate::paths::simplify_path(&workspace.root),
        )?;
        db::clear_workspace_data(&mut core.db)?;
        if let Some(imported) = import_legacy(&mut core.db, &workspace.root) {
            eprintln!("[skillmanager] 已从旧版元数据只读导入 {imported} 个包");
            db::rebuild_fts_all(&core.db)?;
        }
        {
            let CoreState { db, agents, .. } = &mut *core;
            let mut warnings = mounts::reconcile_mounts(db, agents, &workspace.packs_dir)?;
            if !warnings.is_empty() {
                eprintln!("[skillmanager] {}", warnings.join("；"));
                warnings.clear();
            }
        }
        core.workspace = Some(workspace.clone());
        core.workspace_source = Some("user".to_string());
        core.workspace_error = None;
        core.scan = crate::models::ScanStatus {
            last_scan_at: db::meta_get(&core.db, "last_scan_at").unwrap_or(None),
            ..Default::default()
        };
        Ok(())
    })();

    if let Err(err) = setup_result {
        state
            .inner
            .scan_lock
            .store(false, std::sync::atomic::Ordering::SeqCst);
        return Err(err);
    }

    watcher::stop_watcher(&state.inner);
    if let Err(err) = watcher::start_watcher(
        app.clone(),
        state.inner.clone(),
        workspace.packs_dir.clone(),
    ) {
        eprintln!("[skillmanager] 文件监听启动失败：{err}");
    }
    let _ = start_scan(app, state.inner.clone(), ScanMode::Incremental);
    let core = state.inner.core.lock();
    core.build_bootstrap(env!("CARGO_PKG_VERSION"))
}

#[tauri::command]
pub fn update_summary(state: State<'_, AppState>, input: SummaryInput) -> AppResult<SummaryResult> {
    let mut core = state.inner.core.lock();
    db::update_summary(&mut core.db, &input.pack_slug, &input.summary)
}

#[tauri::command]
pub fn open_external(app: AppHandle, input: UrlInput) -> AppResult<()> {
    let url = input.url.trim();
    let valid_scheme = url.starts_with("https://") || url.starts_with("http://");
    if !valid_scheme || url.len() > 2048 || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(AppError::invalid("只允许打开合法的 http/https 链接"));
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| AppError::io(format!("打开外部链接失败：{e}")))
}

#[tauri::command]
pub fn report_ui_ready(state: State<'_, AppState>, metrics: StartupMetrics) -> StartupReport {
    write_ready(&state.inner, metrics.bootstrap_ms, metrics.first_frame_ms)
}
