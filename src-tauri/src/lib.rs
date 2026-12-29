pub mod db;
pub mod ai_selection;
pub mod burst;
pub mod decoder;
pub mod exporter;
pub mod models;
pub mod network;
pub mod npu_engine;
pub mod protocol;
pub mod scanner;
pub mod similarity;

use std::path::{Path, PathBuf};
use tauri::{AppHandle, State};

use crate::db::Database;
use crate::decoder::ImageDecoder;
use crate::exporter::Exporter;
use crate::models::{ExifSummary, ExportConfig, ExportProgress, PhotoGroup, ScanSummary, TrashSummary, WorkspaceRecord};
use crate::protocol::{handle_protocol_request, CUSTOM_PROTOCOL_SCHEME};
use crate::scanner::DirectoryScanner;

#[tauri::command]
fn get_ai_selection_settings(state: State<'_, AppState>) -> Result<ai_selection::AiSelectionSettings, String> {
    ai_selection::load_settings(&state.db).map_err(|error| format!("{error:#}"))
}

#[tauri::command]
fn save_ai_selection_settings(
    enabled: bool,
    base_url: String,
    model: String,
    api_key: Option<String>,
    clear_api_key: bool,
    dual_model_fusion: Option<bool>,
    vram_profile: Option<String>,
    eye_model_tier: Option<String>,
    state: State<'_, AppState>,
) -> Result<ai_selection::AiSelectionSettings, String> {
    ai_selection::save_settings(
        &state.db,
        enabled,
        &base_url,
        &model,
        api_key.as_deref(),
        clear_api_key,
        dual_model_fusion,
        vram_profile.as_deref(),
        eye_model_tier.as_deref(),
    )
    .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
async fn create_specialized_vlm_profile(
    base_model_tag: String,
    vram_profile: Option<String>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    ai_selection::create_specialized_vlm_profile(
        &state.db,
        &base_model_tag,
        vram_profile.as_deref(),
    )
    .await
    .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
fn set_eye_model_tier(
    tier: String,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let parsed = npu_engine::EyeModelTier::from_str_opt(Some(&tier));
    state
        .db
        .set_app_settings(&[("eye_model_tier", parsed.as_str())])
        .map_err(|e| format!("保存人眼模型档位失败: {e}"))?;
    npu_engine::set_active_eye_model_tier(parsed);
    Ok(serde_json::json!({
        "eyeModelTier": parsed.as_str(),
        "eyeProAvailable": npu_engine::is_eye_pro_available(),
    }))
}

#[tauri::command]
async fn probe_local_vlm_status(
    state: State<'_, AppState>,
) -> Result<ai_selection::LocalVlmStatus, String> {
    ai_selection::probe_local_vlm_status(&state.db)
        .await
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
async fn ensure_ollama_running(
    state: State<'_, AppState>,
) -> Result<ai_selection::LocalVlmStatus, String> {
    ai_selection::ensure_ollama_running(&state.db)
        .await
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
async fn install_managed_ollama(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ai_selection::LocalVlmStatus, String> {
    ai_selection::install_managed_ollama(&state.db, &app)
        .await
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
async fn pull_enhanced_model(
    model_tag: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    ai_selection::pull_enhanced_model(&state.db, &app, &model_tag)
        .await
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
async fn delete_enhanced_model(
    model_tag: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    ai_selection::delete_enhanced_model(&state.db, &model_tag)
        .await
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
async fn test_ai_connection(state: State<'_, AppState>) -> Result<String, String> {
    ai_selection::test_connection(&state.db).await.map_err(|error| format!("{error:#}"))
}

#[tauri::command]
async fn start_ai_selection(
    photos: Vec<crate::models::PhotoGroup>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    ai_selection::rank_photos(&state.db, &app, photos).await.map_err(|error| format!("{error:#}"))
}

/// 全局共享状态
pub struct AppState {
    pub db: Database,
}

// =========================================================================
// Tauri 2.0 Commands (前后端通信指令系统)
// 注意：在 lib.rs 内部使用非 pub 函数定义命令，避免宏生成同名内部导出冲突
// =========================================================================

/// 扫描指定目录并执行 JPG+RAW 智能配对，并自动加载本地已暂存的打标进度
#[tauri::command]
async fn scan_directory(
    path: String,
    recursive: Option<bool>,
    state: State<'_, AppState>,
) -> Result<ScanSummary, String> {
    let dir_path = PathBuf::from(&path);
    if !dir_path.exists() || !dir_path.is_dir() {
        return Err(format!("指定路径不存在或不是有效目录: {}", path));
    }

    let is_recursive = recursive.unwrap_or(false);
    let db = state.db.clone();

    // 在 Tokio 异步工作线程中运行扫描
    tokio::task::spawn_blocking(move || {
        let mut summary = DirectoryScanner::scan(&dir_path, is_recursive)
            .map_err(|e| format!("扫描目录失败: {}", e))?;

        // 1. 记录工作区至 SQLite
        let _ = db.record_workspace(&path, None);

        // 2. 从 SQLite 读取该目录下所有已保存的评级/旗标数据并进行签名对齐 (支持递归子目录)
        let metadata_res = if is_recursive {
            db.get_metadata_for_folder_tree(&path)
        } else {
            db.get_metadata_for_folder(&path)
        };

        if let Ok(saved_meta) = metadata_res {
            for group in &mut summary.groups {
                let sig = group.signature();
                if let Some(record) = saved_meta.get(&sig) {
                    group.rating = record.rating;
                    group.flag = record.flag;
                    group.color_label = record.color_label.clone();
                    group.tags = record.tags.clone();
                }
            }
        }

        Ok(summary)
    })
    .await
    .map_err(|e| format!("扫描任务执行失败: {}", e))?
}

/// 快速提取指定图片或 RAW 文件的 EXIF 摘要参数
#[tauri::command]
async fn get_file_exif(path: String) -> Result<Option<ExifSummary>, String> {
    let file_path = PathBuf::from(&path);
    if !file_path.exists() {
        return Err(format!("文件不存在: {}", path));
    }

    tokio::task::spawn_blocking(move || Ok(ImageDecoder::extract_exif_summary(&file_path)))
        .await
        .map_err(|e| format!("EXIF 任务失败: {}", e))?
}

/// 获取系统可用的物理磁盘与外置存储挂载点 (SD卡/TF卡/PSSD)
#[tauri::command]
fn check_mount_points() -> Result<Vec<String>, String> {
    let mut mounts = Vec::new();

    #[cfg(target_os = "windows")]
    {
        for drive in b'C'..=b'Z' {
            let drive_path = format!("{}:\\", drive as char);
            if Path::new(&drive_path).exists() {
                mounts.push(drive_path);
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        let user = std::env::var("USER").unwrap_or_default();
        let mut possible_roots = vec![
            format!("/run/media/{}", user),
            format!("/media/{}", user),
            "/mnt".to_string(),
        ];
        if let Ok(uid) = std::fs::read_to_string("/proc/self/status").map(|s| {
            s.lines()
                .find(|l| l.starts_with("Uid:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .unwrap_or("")
                .to_string()
        }) {
            if !uid.is_empty() {
                possible_roots.push(format!("/run/user/{}/gvfs", uid));
            }
        }

        for root in &possible_roots {
            let p = Path::new(root);
            if p.is_dir() {
                if let Ok(entries) = std::fs::read_dir(p) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.is_dir() {
                            mounts.push(path.to_string_lossy().to_string());
                        }
                    }
                }
            }
        }
    }

    Ok(mounts)
}

/// 原子单独更新星级评分 (0-5)
#[tauri::command]
async fn update_photo_rating(
    signature: String,
    base_name: String,
    folder_path: String,
    rating: u8,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        db.update_rating(&signature, &base_name, &folder_path, rating)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 原子单独更新旗标状态 (Pick: 1, Unflag: 0, Reject: -1)
#[tauri::command]
async fn update_photo_flag(
    signature: String,
    base_name: String,
    folder_path: String,
    flag: i8,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        db.update_flag(&signature, &base_name, &folder_path, flag)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 原子单独更新色彩标签
#[tauri::command]
async fn update_photo_color_label(
    signature: String,
    base_name: String,
    folder_path: String,
    color_label: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        db.update_color_label(&signature, &base_name, &folder_path, &color_label)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 批量更新照片标记状态 (全量批量打标)
#[tauri::command]
async fn batch_update_photo_status(
    records: Vec<(String, String, String, u8, i8, String)>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        db.batch_upsert_metadata(&records)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 获取最近打开的工作区历史
#[tauri::command]
async fn get_recent_workspaces(state: State<'_, AppState>) -> Result<Vec<WorkspaceRecord>, String> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || db.get_recent_workspaces().map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

/// 执行类 LrC 快捷导出与 XMP 侧车文件生成
#[tauri::command]
async fn execute_export(
    config: ExportConfig,
    app_handle: AppHandle,
) -> Result<ExportProgress, String> {
    tokio::task::spawn_blocking(move || {
        tokio::runtime::Handle::current().block_on(async {
            Exporter::execute(&config, Some(&app_handle))
                .await
                .map_err(|e| format!("导出任务异常: {:#}", e))
        })
    })
    .await
    .map_err(|e| format!("导出工作线程异常: {}", e))?
}

/// 原子单独更新照片关键字与生态标签 (持久化至 SQLite)
#[tauri::command]
async fn update_photo_tags(
    signature: String,
    base_name: String,
    folder_path: String,
    tags: Vec<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        db.update_tags(&signature, &base_name, &folder_path, &tags)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 获取本机 NPU / GPU / CPU 算力硬件驱动能力列表与当前激活驱动
#[tauri::command]
fn get_compute_capabilities(
    state: State<'_, AppState>,
) -> Result<npu_engine::ComputeCapabilities, String> {
    let saved = state
        .db
        .get_app_setting("compute_backend")
        .ok()
        .flatten();
    Ok(npu_engine::NpuEngine::probe_capabilities(saved.as_deref()))
}

/// 切换并持久化用户选择的算力驱动方式 ("auto" | "npu" | "gpu" | "cpu_ai" | "cpu_classic")
#[tauri::command]
fn set_compute_backend(
    backend: String,
    state: State<'_, AppState>,
) -> Result<npu_engine::ComputeCapabilities, String> {
    let norm = npu_engine::ComputeBackend::from_str_opt(Some(&backend));
    state
        .db
        .set_app_settings(&[("compute_backend", norm.as_str())])
        .map_err(|e| format!("保存驱动设置失败: {e}"))?;
    Ok(npu_engine::NpuEngine::probe_capabilities(Some(norm.as_str())))
}

/// 调用 NPU / GPU / CPU 神经大模型批量评估人眼 100% 裁切像素块的合焦锐度与诊断评语
#[tauri::command]
async fn evaluate_eye_focus_neural(
    patches: Vec<npu_engine::EyePatchInput>,
    compute_backend: Option<String>,
    state: State<'_, AppState>,
) -> Result<npu_engine::EyeFocusBatchResponse, String> {
    let saved_backend = state
        .db
        .get_app_setting("compute_backend")
        .ok()
        .flatten();
    tokio::task::spawn_blocking(move || {
        let chosen = compute_backend.or(saved_backend);
        let backend = npu_engine::ComputeBackend::from_str_opt(chosen.as_deref());
        Ok(npu_engine::NpuEngine::evaluate_eye_focus(patches, backend))
    })
    .await
    .map_err(|e| format!("人眼对焦神经网络评估异常: {}", e))?
}

/// 调用 MIT 许可的 YuNet ONNX 模型检出中远景/戴帽人像与双眼坐标 (作为 MediaPipe 漏检的强力接管)
#[tauri::command]
async fn detect_faces_yunet(
    path: String,
    compute_backend: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<npu_engine::YunetFaceDetection>, String> {
    let saved_backend = state
        .db
        .get_app_setting("compute_backend")
        .ok()
        .flatten();
    tokio::task::spawn_blocking(move || {
        let chosen = compute_backend.or(saved_backend);
        let backend = npu_engine::ComputeBackend::from_str_opt(chosen.as_deref());
        Ok(npu_engine::NpuEngine::detect_faces_yunet(
            std::path::Path::new(&path),
            backend,
        ))
    })
    .await
    .map_err(|e| format!("YuNet 人脸检测异常: {}", e))?
}

/// 使用 YuNet (MIT) + SFace (Apache 2.0) 对照片库按人物身份聚类 (支持合照多人识别)
#[tauri::command]
async fn cluster_faces_by_person(
    mut photos: Vec<crate::models::PhotoGroup>,
    threshold: Option<f32>,
    compute_backend: Option<String>,
    state: State<'_, AppState>,
) -> Result<
    (
        Vec<crate::models::PhotoGroup>,
        Vec<crate::models::PersonCluster>,
        npu_engine::InferenceTelemetry,
    ),
    String,
> {
    let saved_backend = state
        .db
        .get_app_setting("compute_backend")
        .ok()
        .flatten();
    tokio::task::spawn_blocking(move || {
        let chosen = compute_backend.or(saved_backend);
        let backend = npu_engine::ComputeBackend::from_str_opt(chosen.as_deref());
        let th = threshold.unwrap_or(0.50);
        let (clusters, telemetry) =
            npu_engine::NpuEngine::cluster_faces_by_person(&mut photos, th, backend);
        Ok((photos, clusters, telemetry))
    })
    .await
    .map_err(|e| format!("人物聚类任务异常: {}", e))?
}

/// 执行毫秒级高速连拍聚合算法 (支持 NPU/GPU/CPU 驱动焦点锐度选优并标定 Best Shot)
#[tauri::command]
async fn cluster_burst_photos(
    mut photos: Vec<crate::models::PhotoGroup>,
    config: Option<crate::models::BurstConfig>,
    state: State<'_, AppState>,
) -> Result<
    (
        Vec<crate::models::PhotoGroup>,
        Vec<crate::models::BurstCluster>,
        npu_engine::InferenceTelemetry,
    ),
    String,
> {
    let saved_backend = state
        .db
        .get_app_setting("compute_backend")
        .ok()
        .flatten();
    tokio::task::spawn_blocking(move || {
        let mut cfg = config.unwrap_or_default();
        if cfg.compute_backend.is_none() {
            cfg.compute_backend = saved_backend;
        }
        let (clusters, telemetry) =
            crate::burst::BurstDetector::cluster_with_telemetry(&mut photos, &cfg);
        Ok((photos, clusters, telemetry))
    })
    .await
    .map_err(|e| format!("连拍聚合任务执行异常: {}", e))?
}

/// 为指定单张照片在其同目录下写入/更新行业标准 XMP 侧车文件 (支持生态层级与平铺关键字)
#[tauri::command]
async fn write_photo_xmp(
    photo: crate::models::PhotoGroup,
    extra_keywords: Option<Vec<String>>,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let xmp_path = Exporter::write_xmp_sidecar_for_photo(&photo, extra_keywords.as_deref())
            .map_err(|e| format!("写入 XMP 侧车文件失败: {:#}", e))?;
        Ok(xmp_path.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| format!("XMP 写入任务异常: {}", e))?
}

/// 执行严格去重与同主体视觉聚类分析 (支持 NPU/GPU/CPU 驱动 128-D 语义嵌入与 64-bit dHash 混合聚类)
#[tauri::command]
async fn detect_similarity_and_duplicates(
    mut photos: Vec<crate::models::PhotoGroup>,
    config: Option<crate::models::SimilarityConfig>,
    state: State<'_, AppState>,
) -> Result<
    (
        Vec<crate::models::PhotoGroup>,
        Vec<crate::models::SubjectCluster>,
        npu_engine::InferenceTelemetry,
    ),
    String,
> {
    let saved_backend = state
        .db
        .get_app_setting("compute_backend")
        .ok()
        .flatten();
    tokio::task::spawn_blocking(move || {
        let mut cfg = config.unwrap_or_default();
        if cfg.compute_backend.is_none() {
            cfg.compute_backend = saved_backend;
        }
        let (clusters, telemetry) =
            crate::similarity::SimilarityDetector::detect_with_telemetry(&mut photos, &cfg);
        Ok((photos, clusters, telemetry))
    })
    .await
    .map_err(|e| format!("去重与相似度分析任务异常: {}", e))?
}

#[cfg(target_os = "windows")]
fn move_single_path_to_trash_platform(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;

    #[repr(C)]
    #[allow(non_snake_case)]
    struct SHFILEOPSTRUCTW {
        hwnd: isize,
        wFunc: u32,
        pFrom: *const u16,
        pTo: *const u16,
        fFlags: u16,
        fAnyOperationsAborted: i32,
        hNameMappings: *mut std::ffi::c_void,
        lpszProgressTitle: *const u16,
    }

    #[link(name = "shell32")]
    extern "system" {
        fn SHFileOperationW(lpFileOp: *mut SHFILEOPSTRUCTW) -> i32;
    }

    // 双 NULL 结尾的 UTF-16 路径字符串
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    wide.push(0);

    const FO_DELETE: u32 = 3;
    const FOF_SILENT: u16 = 0x0004;
    const FOF_NOCONFIRMATION: u16 = 0x0010;
    const FOF_ALLOWUNDO: u16 = 0x0040;
    const FOF_NOERRORUI: u16 = 0x0400;

    let mut op = SHFILEOPSTRUCTW {
        hwnd: 0,
        wFunc: FO_DELETE,
        pFrom: wide.as_ptr(),
        pTo: std::ptr::null(),
        fFlags: FOF_SILENT | FOF_NOCONFIRMATION | FOF_ALLOWUNDO | FOF_NOERRORUI,
        fAnyOperationsAborted: 0,
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: std::ptr::null(),
    };

    let res = unsafe { SHFileOperationW(&mut op) };
    if res != 0 || op.fAnyOperationsAborted != 0 {
        return Err(format!("移入回收站失败 (code={}): {}", res, path.display()));
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn move_single_path_to_trash_platform(path: &Path) -> Result<(), String> {
    let status = std::process::Command::new("gio")
        .arg("trash")
        .arg(path)
        .status()
        .map_err(|e| format!("无法调用 gio trash: {}", e))?;
    if !status.success() {
        return Err(format!("gio trash 失败: {}", path.display()));
    }
    Ok(())
}

/// 安全将指定照片组（含关联 RAW / JPG / VIDEO / XMP）移入系统回收站（可恢复，绝不永久删除）
#[tauri::command]
async fn move_photos_to_trash(photos: Vec<PhotoGroup>) -> Result<TrashSummary, String> {
    tokio::task::spawn_blocking(move || {
        let mut summary = TrashSummary {
            moved_photos: 0,
            moved_files: 0,
            freed_bytes: 0,
            errors: Vec::new(),
        };

        for group in &photos {
            let mut candidates: Vec<&PathBuf> = Vec::with_capacity(4);
            if let Some(ref p) = group.std_image {
                candidates.push(p);
            }
            if let Some(ref p) = group.raw_image {
                candidates.push(p);
            }
            if let Some(ref p) = group.video_file {
                candidates.push(p);
            }
            if let Some(ref p) = group.xmp_sidecar {
                candidates.push(p);
            }

            let mut any_ok = false;
            for path in candidates {
                if !path.exists() {
                    continue;
                }
                let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
                match move_single_path_to_trash_platform(path) {
                    Ok(_) => {
                        any_ok = true;
                        summary.moved_files += 1;
                        summary.freed_bytes += size;
                    }
                    Err(err) => {
                        summary.errors.push(err);
                    }
                }
            }
            if any_ok {
                summary.moved_photos += 1;
            }
        }

        Ok(summary)
    })
    .await
    .map_err(|e| format!("回收站清理任务异常: {}", e))?
}

/// 在系统资源管理器/文件管理器中定位并选中指定文件
#[tauri::command]
fn reveal_in_file_manager(path: String) -> Result<(), String> {
    let target = PathBuf::from(&path);
    if !target.exists() {
        return Err(format!("文件不存在: {}", path));
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(format!("/select,{}", target.to_string_lossy()))
            .spawn()
            .map_err(|e| format!("无法打开资源管理器: {}", e))?;
    }
    #[cfg(target_os = "linux")]
    {
        let dir = target.parent().unwrap_or(&target);
        std::process::Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map_err(|e| format!("无法打开文件管理器: {}", e))?;
    }
    Ok(())
}

/// 使用已配置的外部修图软件（如 Photoshop / Lightroom）或系统默认程序打开指定文件
#[tauri::command]
fn open_in_external_editor(path: String, state: State<'_, AppState>) -> Result<(), String> {
    let target = PathBuf::from(&path);
    if !target.exists() {
        return Err(format!("文件不存在: {}", path));
    }
    let editor = state
        .db
        .get_app_setting("external_editor_path")
        .ok()
        .flatten()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    if let Some(editor_bin) = editor {
        std::process::Command::new(&editor_bin)
            .arg(&target)
            .spawn()
            .map_err(|e| format!("无法启动外部修图软件 ({}): {}", editor_bin, e))?;
    } else {
        #[cfg(target_os = "windows")]
        {
            std::process::Command::new("cmd")
                .args(["/C", "start", "", &target.to_string_lossy()])
                .spawn()
                .map_err(|e| format!("无法调用系统默认打开: {}", e))?;
        }
        #[cfg(target_os = "linux")]
        {
            std::process::Command::new("xdg-open")
                .arg(&target)
                .spawn()
                .map_err(|e| format!("无法调用系统默认打开: {}", e))?;
        }
    }
    Ok(())
}

#[tauri::command]
fn get_external_editor(state: State<'_, AppState>) -> Result<Option<String>, String> {
    state
        .db
        .get_app_setting("external_editor_path")
        .map(|opt| opt.filter(|s| !s.trim().is_empty()))
        .map_err(|e| format!("读取外部编辑器设置失败: {}", e))
}

#[tauri::command]
fn set_external_editor(editor_path: Option<String>, state: State<'_, AppState>) -> Result<(), String> {
    let val = editor_path.unwrap_or_default().trim().to_string();
    state
        .db
        .set_app_setting("external_editor_path", &val)
        .map_err(|e| format!("保存外部编辑器设置失败: {}", e))
}

#[tauri::command]
fn get_person_aliases(
    folder_path: String,
    state: State<'_, AppState>,
) -> Result<std::collections::HashMap<String, String>, String> {
    state
        .db
        .get_person_aliases(&folder_path)
        .map_err(|e| format!("读取人物别名失败: {}", e))
}

#[tauri::command]
fn set_person_alias(
    folder_path: String,
    person_id: String,
    alias: String,
    state: State<'_, AppState>,
) -> Result<std::collections::HashMap<String, String>, String> {
    state
        .db
        .set_person_alias(&folder_path, &person_id, &alias)
        .map_err(|e| format!("保存人物别名失败: {}", e))
}

// =========================================================================
// 本地网络设备 / NAS (SMB / UNC / 挂载目录 / 局域网发现)
// =========================================================================

#[tauri::command]
fn get_local_subnet() -> Result<network::LocalSubnetInfo, String> {
    network::detect_local_subnet().map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn discover_lan_nas_devices(
    subnet_prefix: Option<String>,
) -> Result<Vec<network::DiscoveredNas>, String> {
    network::discover_lan_nas_devices(subnet_prefix)
        .await
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn list_network_shares(host: String) -> Result<Vec<network::NetworkShareInfo>, String> {
    tokio::task::spawn_blocking(move || {
        network::list_network_shares(&host).map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn list_network_devices(state: State<'_, AppState>) -> Result<Vec<network::NetworkDevice>, String> {
    network::list_network_devices(&state.db).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
fn save_network_device(
    input: network::SaveNetworkDeviceInput,
    state: State<'_, AppState>,
) -> Result<network::NetworkDevice, String> {
    network::save_network_device(&state.db, input).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
fn delete_network_device(
    device_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<network::NetworkDevice>, String> {
    network::delete_network_device(&state.db, &device_id).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn connect_network_device(
    device_id: Option<String>,
    host: String,
    share: Option<String>,
    custom_path: Option<String>,
    username: Option<String>,
    password: Option<String>,
    state: State<'_, AppState>,
) -> Result<network::NetworkConnectionResult, String> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        network::connect_network_device(
            &db,
            device_id.as_deref(),
            &host,
            share.as_deref().unwrap_or(""),
            custom_path.as_deref(),
            username.as_deref(),
            password.as_deref(),
        )
        .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

// =========================================================================
// Tauri 2.0 入口与生命周期构建器
// =========================================================================

pub fn run() {
    let db = Database::init().expect("本地 SQLite 持久化数据库初始化失败");
    let state = AppState { db };

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .manage(state)
        // 注册 photoselect:// 自定义异步二进制流协议 (零 Base64 开销)
        .register_asynchronous_uri_scheme_protocol(
            CUSTOM_PROTOCOL_SCHEME,
            |_app, request, responder| {
                std::thread::spawn(move || {
                    let response = handle_protocol_request(&request);
                    responder.respond(response);
                });
            },
        )
        .invoke_handler(tauri::generate_handler![
            scan_directory,
            get_file_exif,
            check_mount_points,
            update_photo_rating,
            update_photo_flag,
            update_photo_color_label,
            update_photo_tags,
            batch_update_photo_status,
            get_recent_workspaces,
            execute_export,
            cluster_burst_photos,
            detect_similarity_and_duplicates,
            get_compute_capabilities,
            set_compute_backend,
            evaluate_eye_focus_neural,
            detect_faces_yunet,
            cluster_faces_by_person,
            write_photo_xmp,
            get_ai_selection_settings,
            save_ai_selection_settings,
            create_specialized_vlm_profile,
            set_eye_model_tier,
            probe_local_vlm_status,
            ensure_ollama_running,
            install_managed_ollama,
            pull_enhanced_model,
            delete_enhanced_model,
            test_ai_connection,
            start_ai_selection,
            move_photos_to_trash,
            reveal_in_file_manager,
            open_in_external_editor,
            get_external_editor,
            set_external_editor,
            get_person_aliases,
            set_person_alias,
            get_local_subnet,
            discover_lan_nas_devices,
            list_network_shares,
            list_network_devices,
            save_network_device,
            delete_network_device,
            connect_network_device,
        ])
        .build(tauri::generate_context!())
        .expect("PhotoSelect Desktop 运行时启动异常")
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                ai_selection::stop_managed_ollama();
            }
        });
}
