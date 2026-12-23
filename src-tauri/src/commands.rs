use serde::Deserialize;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

use crate::db;
use crate::error::{codes, AppError, AppResult};
use crate::legacy::import_legacy;
use crate::models::{
    AppUpdateInfo, AutoUpdateResult, BatchResult, Bootstrap, ClearResult, InstallBatchInput,
    InstallBatchResult, InstallFailure, InstallInput, InstallJob, InstallJobIdInput, InstallResult,
    ListQuery, MetadataImportInput, MetadataImportResult, PackDetail, PackListResponse, Prefs,
    ReclassifyResult, ScanStarted, SkillDocument, SkillListResponse, SkillProfileInput,
    SkillProfileResult, SkillUpdateInfo, SkillUpdateResult, SourceProbeInput, SourceProbeResult,
    StartupMetrics, StartupReport, SummaryResult,
};
use crate::state::{report_ui_ready as write_ready, start_scan, AppState, CoreState, ScanMode};
use crate::watcher;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackDetailInput {
    pub slug: String,
    #[serde(default)]
    pub agent_ids: Vec<String>,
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
    #[serde(default)]
    pub agent_ids: Vec<String>,
    pub enabled: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchInput {
    pub packs: Vec<String>,
    #[serde(default)]
    pub agent_ids: Vec<String>,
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

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeDocInput {
    pub agent_id: String,
    pub path: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillSlugInput {
    pub slug: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetInput {
    pub asset_name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataFileInput {
    pub path: String,
}

fn resolve_agent_ids(
    conn: &rusqlite::Connection,
    agents: &[crate::agents::AgentDef],
    requested: &[String],
) -> AppResult<Vec<String>> {
    if !requested.is_empty() {
        return Ok(requested.to_vec());
    }
    Ok(db::load_prefs(conn, agents)?.selected_agents)
}

#[tauri::command]
pub fn bootstrap(state: State<'_, AppState>) -> AppResult<Bootstrap> {
    let core = state.inner.core.lock();
    core.build_bootstrap(env!("CARGO_PKG_VERSION"), &state.inner.data_dir)
}

#[tauri::command]
pub fn list_packs(state: State<'_, AppState>, mut input: ListQuery) -> AppResult<PackListResponse> {
    let core = state.inner.core.lock();
    if input.agent_ids.is_empty() {
        input.agent_ids = db::load_prefs(&core.db, &core.agents)?.selected_agents;
    }
    db::list_packs(&core.db, &input, &core.agents)
}

#[tauri::command]
pub fn list_skills(state: State<'_, AppState>, input: ListQuery) -> AppResult<SkillListResponse> {
    let core = state.inner.core.lock();
    db::list_skills(&core.db, &input, &core.agents)
}

#[tauri::command]
pub async fn get_pack_detail(
    state: State<'_, AppState>,
    input: PackDetailInput,
) -> AppResult<PackDetail> {
    let inner = state.inner.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let core = inner.core.lock();
        let selected = resolve_agent_ids(&core.db, &core.agents, &input.agent_ids)?;
        let root = core.workspace.as_ref().map(|ws| ws.root.clone());
        db::get_pack_detail(
            &core.db,
            &input.slug,
            &selected,
            &core.agents,
            root.as_deref(),
        )
    })
    .await
    .map_err(|e| AppError::internal(format!("读取技能详情失败：{e}")))?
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
pub fn set_pack_enabled(state: State<'_, AppState>, input: ToggleInput) -> AppResult<BatchResult> {
    let mut core = state.inner.core.lock();
    let Some(ws) = core.workspace.clone() else {
        return Err(AppError::workspace("尚未配置技能库 workspace"));
    };
    let CoreState { db, agents, .. } = &mut *core;
    let agent_ids = resolve_agent_ids(db, agents, &input.agent_ids)?;
    Ok(crate::mounts::toggle_for_agents(
        db,
        agents,
        &ws.packs_dir,
        &input.pack_slug,
        &agent_ids,
        input.enabled,
    ))
}

#[tauri::command]
pub fn batch_set_enabled(state: State<'_, AppState>, input: BatchInput) -> AppResult<BatchResult> {
    let mut core = state.inner.core.lock();
    let Some(ws) = core.workspace.clone() else {
        return Err(AppError::workspace("尚未配置技能库 workspace"));
    };
    let CoreState { db, agents, .. } = &mut *core;
    let agent_ids = resolve_agent_ids(db, agents, &input.agent_ids)?;
    Ok(crate::mounts::batch_set_enabled(
        db,
        agents,
        &ws.packs_dir,
        &input.packs,
        &agent_ids,
        input.enabled,
    ))
}

#[tauri::command]
pub fn clear_agent(state: State<'_, AppState>, input: ClearInput) -> AppResult<ClearResult> {
    let mut core = state.inner.core.lock();
    let Some(ws) = core.workspace.clone() else {
        return Err(AppError::workspace("尚未配置技能库 workspace"));
    };
    let CoreState { db, agents, .. } = &mut *core;
    crate::mounts::clear_agent(db, agents, &ws.packs_dir, &input.agent_id)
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
            eprintln!("[skillmanager] 已从旧版元数据只读导入 {imported} 个技能");
            db::rebuild_fts_all(&core.db)?;
        }
        {
            let CoreState { db, agents, .. } = &mut *core;
            let mut warnings = crate::mounts::reconcile_mounts(db, agents, &workspace.packs_dir)?;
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
    core.build_bootstrap(env!("CARGO_PKG_VERSION"), &state.inner.data_dir)
}

#[tauri::command]
pub fn update_summary(state: State<'_, AppState>, input: SummaryInput) -> AppResult<SummaryResult> {
    let mut core = state.inner.core.lock();
    db::update_summary(&mut core.db, &input.pack_slug, &input.summary)
}

#[tauri::command]
pub fn update_skill_profile(
    state: State<'_, AppState>,
    input: SkillProfileInput,
) -> AppResult<SkillProfileResult> {
    let mut core = state.inner.core.lock();
    db::update_skill_profile(&mut core.db, &input)
}

#[tauri::command]
pub fn reclassify_all(state: State<'_, AppState>) -> AppResult<ReclassifyResult> {
    let mut core = state.inner.core.lock();
    let updated = db::reclassify_all(&mut core.db)?;
    Ok(ReclassifyResult { updated })
}

#[tauri::command]
pub fn update_prefs(state: State<'_, AppState>, input: Prefs) -> AppResult<Prefs> {
    db::validate_update_repo(&input.update_repo)?;
    let core = state.inner.core.lock();
    db::save_prefs(&core.db, &input, &core.agents)
}

#[tauri::command]
pub async fn install_skill(
    state: State<'_, AppState>,
    input: InstallInput,
) -> AppResult<InstallResult> {
    let inner = state.inner.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let ws = {
            let core = inner.core.lock();
            core.workspace
                .clone()
                .ok_or_else(|| AppError::workspace("尚未配置技能库 workspace"))?
        };
        let prepared = crate::install::prepare_install(&ws, &input)?;
        let mut core = inner.core.lock();
        let CoreState { db, agents, .. } = &mut *core;
        crate::install::install_prepared_single(db, &ws, agents, prepared)
    })
    .await
    .map_err(|e| AppError::internal(format!("安装技能失败：{e}")))?
}

#[tauri::command]
pub async fn install_skills_batch(
    state: State<'_, AppState>,
    input: InstallBatchInput,
) -> AppResult<InstallBatchResult> {
    let inner = state.inner.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let ws = {
            let core = inner.core.lock();
            core.workspace
                .clone()
                .ok_or_else(|| AppError::workspace("尚未配置技能库 workspace"))?
        };
        let mut prepared = Vec::new();
        let mut failed: Vec<InstallFailure> = Vec::new();
        for item in input.inputs {
            match crate::install::prepare_install(&ws, &item) {
                Ok(prepared_item) => prepared.push(prepared_item),
                Err(error) => failed.push(InstallFailure {
                    source: item.path,
                    error,
                }),
            }
        }
        let mut core = inner.core.lock();
        let CoreState { db, agents, .. } = &mut *core;
        crate::install::finish_prepared_batch(db, &ws, agents, prepared, failed)
    })
    .await
    .map_err(|e| AppError::internal(format!("批量安装技能失败：{e}")))?
}

#[tauri::command]
pub fn start_install_jobs(
    app: AppHandle,
    state: State<'_, AppState>,
    input: InstallBatchInput,
) -> AppResult<Vec<InstallJob>> {
    let emit: crate::install_jobs::JobEmitter = std::sync::Arc::new(move |job| {
        use tauri::Emitter;
        let _ = app.emit(crate::install_jobs::EVENT_INSTALL_JOB, job);
    });
    crate::install_jobs::start_install_jobs(state.inner.clone(), input.inputs, emit)
}

#[tauri::command]
pub fn list_install_jobs(state: State<'_, AppState>) -> Vec<InstallJob> {
    state.inner.install_jobs.list()
}

#[tauri::command]
pub fn cancel_install_job(
    app: AppHandle,
    state: State<'_, AppState>,
    input: InstallJobIdInput,
) -> AppResult<InstallJob> {
    let emit: crate::install_jobs::JobEmitter = std::sync::Arc::new(move |job| {
        use tauri::Emitter;
        let _ = app.emit(crate::install_jobs::EVENT_INSTALL_JOB, job);
    });
    crate::install_jobs::cancel_install_job(&state.inner.install_jobs, &emit, &input.id)
}

#[tauri::command]
pub fn clear_finished_install_jobs(state: State<'_, AppState>) -> Vec<InstallJob> {
    crate::install_jobs::clear_finished_install_jobs(&state.inner.install_jobs)
}

#[tauri::command]
pub async fn probe_source_metadata(input: SourceProbeInput) -> AppResult<SourceProbeResult> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::updates::probe_source_metadata(
            &input.url,
            input.branch.as_deref(),
            input.subpath.as_deref(),
        )
    })
    .await
    .map_err(|e| AppError::internal(format!("探查元数据失败：{e}")))?
}

#[tauri::command]
pub fn import_skill_metadata(
    state: State<'_, AppState>,
    input: MetadataImportInput,
) -> AppResult<MetadataImportResult> {
    let mut core = state.inner.core.lock();
    db::import_skill_metadata_json(&mut core.db, &input.json)
}

#[tauri::command]
pub fn read_metadata_file(input: MetadataFileInput) -> AppResult<String> {
    let raw = input.path.trim();
    if raw.is_empty() {
        return Err(AppError::invalid("请选择 JSON 文件"));
    }
    let path = std::path::PathBuf::from(raw);
    if !path.is_absolute() {
        return Err(AppError::invalid("文件路径必须是绝对路径"));
    }
    let canonical = std::fs::canonicalize(&path)
        .map_err(|_| AppError::not_found(format!("文件不存在：{raw}")))?;
    let metadata = std::fs::metadata(&canonical)?;
    if !metadata.is_file() {
        return Err(AppError::invalid("选择的路径不是文件"));
    }
    if metadata.len() > 2 * 1024 * 1024 {
        return Err(AppError::invalid("元数据 JSON 文件过大（最多 2MB）"));
    }
    std::fs::read_to_string(&canonical)
        .map_err(|err| AppError::io(format!("读取 JSON 文件失败：{err}")))
}

#[tauri::command]
pub fn probe_agents(state: State<'_, AppState>) -> AppResult<Vec<crate::models::AgentProbe>> {
    let core = state.inner.core.lock();
    let packs = core.workspace.as_ref().map(|ws| ws.packs_dir.clone());
    Ok(crate::probe::probe_agents(
        &core.db,
        &core.agents,
        packs.as_deref(),
    ))
}

#[tauri::command]
pub fn get_probed_skill_document(
    state: State<'_, AppState>,
    input: ProbeDocInput,
) -> AppResult<crate::models::ProbeSkillDocument> {
    let agent = {
        let core = state.inner.core.lock();
        core.agents
            .iter()
            .find(|a| a.id == input.agent_id)
            .cloned()
            .ok_or_else(|| AppError::invalid(format!("未知的智能体：{}", input.agent_id)))?
    };
    crate::probe::read_probed_document(&agent, &input.path)
}

#[tauri::command]
pub async fn check_skill_update(
    state: State<'_, AppState>,
    input: SkillSlugInput,
) -> AppResult<SkillUpdateInfo> {
    let inner = state.inner.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (source, stored) = {
            let core = inner.core.lock();
            let source = db::get_pack_source(&core.db, &input.slug)?
                .ok_or_else(|| AppError::not_found(format!("未找到技能：{}", input.slug)))?;
            let (_, sha) = db::remote_head(&core.db, &input.slug)?;
            (
                source,
                if sha.trim().is_empty() {
                    None
                } else {
                    Some(sha)
                },
            )
        };
        let info = crate::updates::check_skill_update_remote(&source, stored.as_deref());
        {
            let core = inner.core.lock();
            db::save_pack_update(&core.db, &info)?;
        }
        Ok(info)
    })
    .await
    .map_err(|e| AppError::internal(format!("检查技能更新失败：{e}")))?
}

#[tauri::command]
pub async fn update_skill(
    state: State<'_, AppState>,
    input: SkillSlugInput,
) -> AppResult<SkillUpdateResult> {
    let inner = state.inner.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (workspace, source) = {
            let core = inner.core.lock();
            let Some(ws) = core.workspace.clone() else {
                return Err(AppError::workspace("尚未配置技能库 workspace"));
            };
            let source = db::get_pack_source(&core.db, &input.slug)?
                .ok_or_else(|| AppError::not_found(format!("未找到技能：{}", input.slug)))?;
            (ws, source)
        };
        let prepared = crate::updates::prepare_skill_update(&workspace, &source)?;
        let mut core = inner.core.lock();
        let CoreState { db, agents, .. } = &mut *core;
        let result =
            crate::updates::apply_skill_update(db, &workspace, agents, &input.slug, &prepared);
        if result.is_err() {
            prepared.cleanup();
        }
        result
    })
    .await
    .map_err(|e| AppError::internal(format!("更新技能失败：{e}")))?
}

#[tauri::command]
pub fn scan_skill_updates(app: AppHandle, state: State<'_, AppState>) -> AppResult<ScanStarted> {
    let started = crate::updates::start_skill_update_scan(app, state.inner.clone())?;
    if !started {
        return Err(AppError::new(
            codes::SCAN_RUNNING,
            "已有技能更新检查正在进行",
        ));
    }
    Ok(ScanStarted { started: true })
}

#[tauri::command]
pub fn get_app_update_latest(state: State<'_, AppState>) -> AppResult<Option<AppUpdateInfo>> {
    let core = state.inner.core.lock();
    db::get_app_update_latest(&core.db)
}

#[tauri::command]
pub async fn check_app_update(state: State<'_, AppState>) -> AppResult<AppUpdateInfo> {
    let inner = state.inner.clone();
    tauri::async_runtime::spawn_blocking(move || crate::updates::check_app_update_flow(&inner))
        .await
        .map_err(|e| AppError::internal(format!("检查更新失败：{e}")))?
}

#[tauri::command]
pub async fn maybe_auto_update(state: State<'_, AppState>) -> AppResult<AutoUpdateResult> {
    let inner = state.inner.clone();
    tauri::async_runtime::spawn_blocking(move || crate::updates::maybe_auto_update(&inner))
        .await
        .map_err(|e| AppError::internal(format!("自动检查更新失败：{e}")))?
}

#[tauri::command]
pub async fn download_app_update(
    state: State<'_, AppState>,
    input: AssetInput,
) -> AppResult<AppUpdateInfo> {
    let inner = state.inner.clone();
    tauri::async_runtime::spawn_blocking(move || {
        crate::updates::download_app_update_asset(&inner, &input.asset_name)
    })
    .await
    .map_err(|e| AppError::internal(format!("下载更新失败：{e}")))?
}

#[tauri::command]
pub fn install_app_update(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    crate::updates::install_downloaded_app_update(&state.inner, &app)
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
