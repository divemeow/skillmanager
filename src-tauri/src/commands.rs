use serde::Deserialize;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

use crate::db;
use crate::error::{codes, AppError, AppResult};
use crate::legacy::import_legacy;
use crate::models::{
    AppUpdateInfo, AutoUpdateResult, BackgroundTask, BatchResult, Bootstrap, CategoryCount,
    ClearResult, InstallBatchInput, InstallBatchResult, InstallFailure, InstallInput,
    InstallResult, ListQuery, MetadataImportInput, MetadataImportResult, PackDetail,
    PackListResponse, Prefs, ReclassifyResult, ScanStarted, SkillBackup, SkillDocument,
    SkillListResponse, SkillProfileInput, SkillProfileResult, SkillSummaryResult, SkillUpdateInfo,
    SourceProbeInput, SourceProbeResult, StartupMetrics, StartupReport, SummaryResult, TaskIdInput,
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
pub struct SkillRollbackInput {
    pub slug: String,
    #[serde(default)]
    pub backup: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillSummaryInput {
    pub skill_id: String,
    pub summary: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SummariesImportInput {
    pub pack_slug: String,
    pub json: String,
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

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentTargetInput {
    pub path: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryNameInput {
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryRenameInput {
    pub from: String,
    pub to: String,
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
        let mut detail = db::get_pack_detail(
            &core.db,
            &input.slug,
            &selected,
            &core.agents,
            root.as_deref(),
        )?;
        if let Some(ws) = core.workspace.as_ref() {
            let references =
                crate::mounts::reference_names_for_pack(&core.agents, &ws.packs_dir, &input.slug);
            for skill in &mut detail.skills {
                if let Some(reference) = references.get(&skill.rel_dir) {
                    skill.reference = reference.clone();
                }
            }
        }
        Ok(detail)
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
    let mut doc = db::get_skill_document(&core.db, &input.skill_id)?;
    if let Some(ws) = core.workspace.as_ref() {
        let references =
            crate::mounts::reference_names_for_pack(&core.agents, &ws.packs_dir, &doc.pack_slug);
        if let Some(reference) = references.get(&doc.rel_dir) {
            doc.reference = reference.clone();
        }
    }
    Ok(doc)
}

#[tauri::command]
pub fn update_skill_summary(
    state: State<'_, AppState>,
    input: SkillSummaryInput,
) -> AppResult<SkillSummaryResult> {
    let core = state.inner.core.lock();
    db::update_skill_summary(&core.db, &input.skill_id, &input.summary)
}

#[tauri::command]
pub fn import_skill_summaries(
    state: State<'_, AppState>,
    input: SummariesImportInput,
) -> AppResult<MetadataImportResult> {
    let core = state.inner.core.lock();
    db::import_skill_summaries_json(&core.db, &input.pack_slug, &input.json)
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
pub fn update_prefs(app: AppHandle, state: State<'_, AppState>, input: Prefs) -> AppResult<Prefs> {
    db::validate_update_repo(&input.update_repo)?;
    let core = state.inner.core.lock();
    let old = db::load_prefs(&core.db, &core.agents)?;
    if input.autostart != old.autostart {
        crate::autostart::set_autostart(input.autostart)?;
    }
    let saved = match db::save_prefs(&core.db, &input, &core.agents) {
        Ok(saved) => saved,
        Err(err) => {
            if input.autostart != old.autostart {
                let _ = crate::autostart::set_autostart(old.autostart);
            }
            return Err(err);
        }
    };
    let visible = saved.keep_tray || state.inner.launch_hidden;
    if let Err(err) = crate::tray::sync_tray(&app, visible) {
        let mut revert = saved.clone();
        revert.keep_tray = old.keep_tray;
        let _ = db::save_prefs(&core.db, &revert, &core.agents);
        if input.autostart != old.autostart {
            let _ = crate::autostart::set_autostart(old.autostart);
        }
        return Err(err);
    }
    Ok(saved)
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
    state: State<'_, AppState>,
    input: InstallBatchInput,
) -> AppResult<Vec<BackgroundTask>> {
    crate::tasks::start_install_jobs(&state.inner, input.inputs)
}

#[tauri::command]
pub fn list_tasks(state: State<'_, AppState>) -> Vec<BackgroundTask> {
    crate::tasks::list_tasks(&state.inner)
}

#[tauri::command]
pub fn cancel_task(state: State<'_, AppState>, input: TaskIdInput) -> AppResult<BackgroundTask> {
    crate::tasks::cancel_task(&state.inner, &input.id)
}

#[tauri::command]
pub fn clear_finished_tasks(state: State<'_, AppState>) -> Vec<BackgroundTask> {
    crate::tasks::clear_finished_tasks(&state.inner)
}

#[tauri::command]
pub fn retry_task(state: State<'_, AppState>, input: TaskIdInput) -> AppResult<BackgroundTask> {
    crate::tasks::retry_task(&state.inner, &input.id)
}

#[tauri::command]
pub fn start_agent_scan(state: State<'_, AppState>) -> AppResult<BackgroundTask> {
    crate::tasks::start_agent_scan(&state.inner)
}

#[tauri::command]
pub fn start_probe_scan(state: State<'_, AppState>) -> AppResult<BackgroundTask> {
    crate::tasks::start_probe_scan(&state.inner)
}

#[tauri::command]
pub fn start_app_update_download(
    state: State<'_, AppState>,
    input: AssetInput,
) -> AppResult<BackgroundTask> {
    crate::tasks::start_app_update_download(&state.inner, &input.asset_name)
}

#[tauri::command]
pub fn add_agent_target(
    state: State<'_, AppState>,
    input: AgentTargetInput,
) -> AppResult<Bootstrap> {
    let mut core = state.inner.core.lock();
    let mut agents = core.agents.clone();
    let added = crate::agents::add_agent_target(
        &mut agents,
        &input.path,
        input.label.as_deref(),
        input.id.as_deref(),
    )?;
    crate::agents::save_agents(&state.inner.data_dir, &agents)?;
    let mut prefs = db::load_prefs(&core.db, &core.agents)?;
    if !prefs.visible_agents.contains(&added.id) {
        prefs.visible_agents.push(added.id.clone());
    }
    db::save_prefs(&core.db, &prefs, &agents)?;
    core.agents = agents;
    core.build_bootstrap(env!("CARGO_PKG_VERSION"), &state.inner.data_dir)
}

#[tauri::command]
pub fn add_category(
    state: State<'_, AppState>,
    input: CategoryNameInput,
) -> AppResult<Vec<CategoryCount>> {
    let core = state.inner.core.lock();
    db::add_category(&core.db, &input.name)
}

#[tauri::command]
pub fn rename_category(
    state: State<'_, AppState>,
    input: CategoryRenameInput,
) -> AppResult<Vec<CategoryCount>> {
    let core = state.inner.core.lock();
    db::rename_category(&core.db, &input.from, &input.to)
}

#[tauri::command]
pub fn delete_category(
    state: State<'_, AppState>,
    input: CategoryNameInput,
) -> AppResult<Vec<CategoryCount>> {
    let core = state.inner.core.lock();
    db::delete_category(&core.db, &input.name)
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
pub fn start_skill_update(
    state: State<'_, AppState>,
    input: SkillSlugInput,
) -> AppResult<BackgroundTask> {
    crate::tasks::start_skill_update(&state.inner, &input.slug)
}

#[tauri::command]
pub fn start_skill_updates(state: State<'_, AppState>) -> AppResult<Vec<BackgroundTask>> {
    crate::tasks::start_skill_updates(&state.inner)
}

#[tauri::command]
pub fn start_skill_rollback(
    state: State<'_, AppState>,
    input: SkillRollbackInput,
) -> AppResult<BackgroundTask> {
    crate::tasks::start_skill_rollback(&state.inner, &input.slug, input.backup.as_deref())
}

#[tauri::command]
pub fn list_skill_backups(
    state: State<'_, AppState>,
    input: SkillSlugInput,
) -> AppResult<Vec<SkillBackup>> {
    let core = state.inner.core.lock();
    let Some(workspace) = core.workspace.as_ref() else {
        return Err(AppError::workspace("尚未配置技能库 workspace"));
    };
    crate::updates::list_skill_backups(workspace, &input.slug)
}

#[tauri::command]
pub fn scan_skill_updates(state: State<'_, AppState>) -> AppResult<ScanStarted> {
    match crate::tasks::start_skill_update_scan(&state.inner)? {
        Some(_) => Ok(ScanStarted { started: true }),
        None => Err(AppError::new(
            codes::SCAN_RUNNING,
            "已有技能更新检查正在进行",
        )),
    }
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
