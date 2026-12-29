use anyhow::{anyhow, bail, Context, Result};
use base64::Engine;
use image::{imageops::FilterType, ImageFormat};
use keyring::Entry;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::Cursor;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

use crate::decoder::ImageDecoder;
use crate::models::PhotoGroup;
use crate::npu_engine::{ComputeBackend, EyeModelTier, NpuEngine};

const KEYRING_SERVICE: &str = "com.photoselect.desktop.ai";
const CLOUD_BATCH_SIZE: usize = 8;
const CLOUD_MAX_EDGE: u32 = 768;
const DEFAULT_OLLAMA_ORIGIN: &str = "http://127.0.0.1:11434";

static DETECTED_VRAM_MB: OnceLock<u64> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct VramRuntimeParams {
    profile: &'static str,
    batch_size: usize,
    max_edge: u32,
    num_ctx: u32,
    num_predict: u32,
}

fn runtime_params_for_profile(profile: &str, vram_mb: u64) -> VramRuntimeParams {
    let resolved = match profile.trim().to_ascii_lowercase().as_str() {
        "low_4gb" | "4gb" => "low_4gb",
        "balanced_6gb" | "6gb" => "balanced_6gb",
        "high_12gb" | "12gb" => "high_12gb",
        _ => {
            if vram_mb >= 10_000 {
                "high_12gb"
            } else if vram_mb >= 5_500 {
                "balanced_6gb"
            } else {
                // Safe default for 4GB GPUs and unknown adapters
                "low_4gb"
            }
        }
    };
    match resolved {
        "high_12gb" => VramRuntimeParams {
            profile: "high_12gb",
            batch_size: 2,
            max_edge: 1024,
            num_ctx: 8192,
            num_predict: 640,
        },
        "balanced_6gb" => VramRuntimeParams {
            profile: "balanced_6gb",
            batch_size: 2,
            max_edge: 768,
            num_ctx: 4096,
            num_predict: 512,
        },
        _ => VramRuntimeParams {
            profile: "low_4gb",
            batch_size: 1,
            max_edge: 640,
            num_ctx: 2048,
            num_predict: 320,
        },
    }
}

pub fn detect_gpu_vram_mb() -> u64 {
    *DETECTED_VRAM_MB.get_or_init(|| {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            use std::process::Command;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            if let Ok(out) = Command::new("nvidia-smi")
                .args(["--query-gpu=memory.total", "--format=csv,noheader,nounits"])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
            {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout);
                    if let Some(max_mb) = s
                        .lines()
                        .filter_map(|line| line.trim().parse::<u64>().ok())
                        .max()
                    {
                        return max_mb;
                    }
                }
            }
        }
        0
    })
}

fn culling_system_prompt(use_fusion: bool) -> &'static str {
    if use_fusion {
        "你是 PhotoSelect 专业摄影选片助手（双模型融合模式）。\
每张照片都会同时提供【图像】与【本地 AI 客观物理指标】（高分辨率主体锐度、曝光、人脸数、最佳/最差人眼合焦分、睁闭眼状态、EXIF 参数）。\
评分权重准则：\
1. 合焦与人眼锐度 (40%)：严格参考本地 ONNX 客观指标；若主眼闭眼/眨眼或锐度 < 45，最高分不得超过 55，recommendation 优先给 reject 或 review。\
2. 表情与瞬间 (25%)：神态自然度、动作完整性与情绪张力。\
3. 构图与裁剪 (20%)：主体突出度、留白、避免误裁头顶或关键关节、背景干净度。\
4. 光影与曝光 (15%)：高光/暗部控制与反差层次。\
仅输出合法 JSON，不要输出思考过程或额外文字：{\"results\":[{\"id\":\"...\",\"score\":0..100,\"recommendation\":\"pick\"|\"review\"|\"reject\",\"reasons\":[\"简短中文理由\"],\"suggestedRating\":0..5,\"suggestedFlag\":-1|0|1}]}。ID 必须与输入完全一致。"
    } else {
        "You are a photo culling assistant. Evaluate each image for technical quality and photographic value. Return only JSON: {\"results\":[{\"id\":string,\"score\":integer 0..100,\"recommendation\":\"pick\"|\"review\"|\"reject\",\"reasons\":[short Chinese strings],\"suggestedRating\":integer 0..5,\"suggestedFlag\":integer -1|0|1}]}. IDs must exactly match input. Do not infer identity, sensitive traits, or facts not visible."
    }
}

fn culling_json_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "results": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string" },
                        "score": { "type": "integer", "minimum": 0, "maximum": 100 },
                        "recommendation": { "type": "string", "enum": ["pick", "review", "reject"] },
                        "reasons": {
                            "type": "array",
                            "items": { "type": "string" },
                            "maxItems": 4
                        },
                        "suggestedRating": { "type": "integer", "minimum": 0, "maximum": 5 },
                        "suggestedFlag": { "type": "integer", "enum": [-1, 0, 1] }
                    },
                    "required": ["id", "score", "recommendation", "reasons", "suggestedRating", "suggestedFlag"]
                }
            }
        },
        "required": ["results"]
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSelectionSettings {
    pub enabled: bool,
    pub base_url: String,
    pub model: String,
    pub has_api_key: bool,
    pub dual_model_fusion: bool,
    pub is_local_endpoint: bool,
    pub vram_profile: String,
    pub recommended_vram_profile: String,
    pub detected_vram_mb: u64,
    pub eye_model_tier: String,
    pub eye_pro_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnhancedModelPreset {
    pub id: String,
    pub name: String,
    pub family: String,
    pub size_label: String,
    pub min_vram_gb: u8,
    pub license: String,
    pub recommended: bool,
    pub description: String,
    pub specialized_id: String,
    pub installed: bool,
    pub specialized_installed: bool,
    pub installed_size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalVlmModelInfo {
    pub name: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalVlmStatus {
    pub ollama_running: bool,
    pub ollama_binary_found: bool,
    pub endpoint: String,
    pub detected_vram_mb: u64,
    pub recommended_vram_profile: String,
    pub installed_models: Vec<LocalVlmModelInfo>,
    pub presets: Vec<EnhancedModelPreset>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnhancedModelProgress {
    pub model: String,
    pub status: String,
    pub completed: u64,
    pub total: u64,
    pub percent: f32,
    pub done: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiPhotoResult {
    pub id: String,
    pub score: u8,
    pub recommendation: String,
    pub reasons: Vec<String>,
    pub suggested_rating: u8,
    pub suggested_flag: i8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiBatchProgress {
    pub completed: usize,
    pub total: usize,
    pub batch: usize,
    pub batches: usize,
    pub results: Vec<AiPhotoResult>,
    pub error: Option<String>,
    pub finished: bool,
}

fn preset_catalog(vram_mb: u64) -> Vec<EnhancedModelPreset> {
    let is_low_vram = vram_mb > 0 && vram_mb < 5_500;
    vec![
        EnhancedModelPreset {
            id: "qwen3-vl:2b".to_string(),
            name: "Qwen3-VL 2B".to_string(),
            family: "Qwen".to_string(),
            size_label: "~1.9 GB".to_string(),
            min_vram_gb: 4,
            license: "Apache 2.0".to_string(),
            recommended: is_low_vram,
            description: "4GB 显卡首选 · 显存占用极低、速度最快，完整支持视觉推理与 JSON Schema".to_string(),
            specialized_id: "photoselect-qwen3vl:2b".to_string(),
            installed: false,
            specialized_installed: false,
            installed_size_bytes: 0,
        },
        EnhancedModelPreset {
            id: "qwen2.5vl:3b".to_string(),
            name: "Qwen2.5-VL 3B".to_string(),
            family: "Qwen".to_string(),
            size_label: "~3.2 GB".to_string(),
            min_vram_gb: 4,
            license: "Apache 2.0".to_string(),
            recommended: !is_low_vram,
            description: "商用友好、中文选片评语与构图/表情理解均衡（4GB 显卡需用 low_4gb 档）".to_string(),
            specialized_id: "photoselect-qwen25vl:3b".to_string(),
            installed: false,
            specialized_installed: false,
            installed_size_bytes: 0,
        },
        EnhancedModelPreset {
            id: "qwen3-vl:4b".to_string(),
            name: "Qwen3-VL 4B".to_string(),
            family: "Qwen".to_string(),
            size_label: "~3.3 GB".to_string(),
            min_vram_gb: 6,
            license: "Apache 2.0".to_string(),
            recommended: false,
            description: "更强的复杂光线/主体关系推理（推荐 6GB+ 显卡，4GB 会部分卸载到内存）".to_string(),
            specialized_id: "photoselect-qwen3vl:4b".to_string(),
            installed: false,
            specialized_installed: false,
            installed_size_bytes: 0,
        },
        EnhancedModelPreset {
            id: "gemma3:4b".to_string(),
            name: "Gemma 3 4B".to_string(),
            family: "Gemma".to_string(),
            size_label: "~3.3 GB".to_string(),
            min_vram_gb: 6,
            license: "Gemma Terms".to_string(),
            recommended: false,
            description: "SigLIP 视觉编码器，画面氛围与构图美学优异（推荐 6GB+ 显卡）".to_string(),
            specialized_id: "photoselect-gemma3:4b".to_string(),
            installed: false,
            specialized_installed: false,
            installed_size_bytes: 0,
        },
    ]
}

fn is_local_url(url_str: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url_str) else {
        return false;
    };
    matches!(parsed.host_str(), Some("localhost" | "127.0.0.1" | "::1" | "[::1]"))
}

fn is_ollama_url(url_str: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url_str) else {
        return false;
    };
    is_local_url(url_str) && parsed.port().unwrap_or(11434) == 11434
}

fn ollama_origin_from_base_url(base_url: Option<&str>) -> String {
    if let Some(raw) = base_url {
        if let Ok(parsed) = reqwest::Url::parse(raw) {
            if is_ollama_url(raw) {
                let host = parsed.host_str().unwrap_or("127.0.0.1");
                return format!("{}://{}:11434", parsed.scheme(), host);
            }
        }
    }
    DEFAULT_OLLAMA_ORIGIN.to_string()
}

fn find_preset(tag: &str) -> Option<EnhancedModelPreset> {
    preset_catalog(detect_gpu_vram_mb())
        .into_iter()
        .find(|p| p.id == tag || p.specialized_id == tag)
}

fn detect_ollama_binary() -> bool {
    #[cfg(target_os = "windows")]
    {
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            let p = Path::new(&local_app_data)
                .join("Programs")
                .join("Ollama")
                .join("ollama.exe");
            if p.exists() {
                return true;
            }
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        let sep = if cfg!(windows) { ';' } else { ':' };
        let exe_name = if cfg!(windows) { "ollama.exe" } else { "ollama" };
        for dir in path_var.split(sep) {
            if !dir.is_empty() && Path::new(dir).join(exe_name).exists() {
                return true;
            }
        }
    }
    false
}

fn key_entry() -> Result<Entry> {
    Entry::new(KEYRING_SERVICE, "provider-api-key").context("Unable to access OS credential store")
}

fn optional_api_key(base_url: &str) -> Result<Option<String>> {
    match key_entry().and_then(|entry| entry.get_password().map_err(Into::into)) {
        Ok(val) if !val.trim().is_empty() => Ok(Some(val)),
        Ok(_) | Err(_) if is_local_url(base_url) => Ok(None),
        Ok(_) => bail!("No API key is saved in the OS credential store"),
        Err(err) => Err(err).context("No API key is saved in the OS credential store"),
    }
}

pub fn load_settings(db: &crate::db::Database) -> Result<AiSelectionSettings> {
    let enabled = db.get_app_setting("ai_selection_enabled")?.as_deref() == Some("true");
    let base_url = db
        .get_app_setting("ai_selection_base_url")?
        .unwrap_or_else(|| "https://api.openai.com/v1".to_string());
    let model = db
        .get_app_setting("ai_selection_model")?
        .unwrap_or_else(|| "gpt-4o-mini".to_string());
    let dual_model_fusion = db
        .get_app_setting("ai_dual_model_fusion")?
        .map(|v| v != "false")
        .unwrap_or(true);
    let detected_vram_mb = detect_gpu_vram_mb();
    let recommended_vram_profile = runtime_params_for_profile("auto", detected_vram_mb)
        .profile
        .to_string();
    let vram_profile = db
        .get_app_setting("ai_vram_profile")?
        .unwrap_or_else(|| "auto".to_string());
    let eye_model_tier_str = db
        .get_app_setting("eye_model_tier")?
        .unwrap_or_else(|| "fast".to_string());
    let eye_tier = EyeModelTier::from_str_opt(Some(eye_model_tier_str.as_str()));
    crate::npu_engine::set_active_eye_model_tier(eye_tier);

    let has_api_key = key_entry()
        .and_then(|entry| entry.get_password().map_err(Into::into))
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false);
    let is_local_endpoint = is_local_url(&base_url);
    Ok(AiSelectionSettings {
        enabled,
        base_url,
        model,
        has_api_key,
        dual_model_fusion,
        is_local_endpoint,
        vram_profile,
        recommended_vram_profile,
        detected_vram_mb,
        eye_model_tier: eye_tier.as_str().to_string(),
        eye_pro_available: crate::npu_engine::is_eye_pro_available(),
    })
}

pub fn save_settings(
    db: &crate::db::Database,
    enabled: bool,
    base_url: &str,
    model: &str,
    new_api_key: Option<&str>,
    clear_api_key: bool,
    dual_model_fusion: Option<bool>,
    vram_profile: Option<&str>,
    eye_model_tier: Option<&str>,
) -> Result<AiSelectionSettings> {
    let base_url = base_url.trim().trim_end_matches('/');
    let model = model.trim();
    if !base_url.is_empty() {
        let parsed = reqwest::Url::parse(base_url).context("Invalid AI Base URL")?;
        if !matches!(parsed.scheme(), "https" | "http") || parsed.host_str().is_none() {
            bail!("Base URL must be an absolute HTTP or HTTPS URL");
        }
    }
    if !model.is_empty() && model.len() > 160 {
        bail!("Model identifier is too long");
    }

    let fusion_val = match dual_model_fusion {
        Some(true) => "true",
        Some(false) => "false",
        None => {
            if db
                .get_app_setting("ai_dual_model_fusion")?
                .map(|v| v != "false")
                .unwrap_or(true)
            {
                "true"
            } else {
                "false"
            }
        }
    };

    let norm_vram = match vram_profile.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("low_4gb") => "low_4gb".to_string(),
        Some("balanced_6gb") => "balanced_6gb".to_string(),
        Some("high_12gb") => "high_12gb".to_string(),
        Some("auto") => "auto".to_string(),
        _ => db
            .get_app_setting("ai_vram_profile")?
            .unwrap_or_else(|| "auto".to_string()),
    };

    let norm_eye_tier = match eye_model_tier {
        Some(s) => EyeModelTier::from_str_opt(Some(s)).as_str().to_string(),
        None => db
            .get_app_setting("eye_model_tier")?
            .unwrap_or_else(|| "fast".to_string()),
    };
    crate::npu_engine::set_active_eye_model_tier(EyeModelTier::from_str_opt(Some(&norm_eye_tier)));

    db.set_app_settings(&[
        ("ai_selection_enabled", if enabled { "true" } else { "false" }),
        ("ai_selection_base_url", base_url),
        ("ai_selection_model", model),
        ("ai_dual_model_fusion", fusion_val),
        ("ai_vram_profile", norm_vram.as_str()),
        ("eye_model_tier", norm_eye_tier.as_str()),
    ])?;

    if new_api_key.map(str::trim).filter(|key| !key.is_empty()).is_some() || clear_api_key {
        let entry = key_entry()?;
        if let Some(key) = new_api_key.map(str::trim).filter(|key| !key.is_empty()) {
            entry
                .set_password(key)
                .context("Unable to save API key in OS credential store")?;
        } else if clear_api_key {
            let _ = entry.delete_credential();
        }
    }
    load_settings(db)
}

pub async fn probe_local_vlm_status(db: &crate::db::Database) -> Result<LocalVlmStatus> {
    let saved_url = db.get_app_setting("ai_selection_base_url").ok().flatten();
    let endpoint = ollama_origin_from_base_url(saved_url.as_deref());
    let ollama_binary_found = detect_ollama_binary();
    let detected_vram_mb = detect_gpu_vram_mb();
    let recommended_vram_profile = runtime_params_for_profile("auto", detected_vram_mb)
        .profile
        .to_string();

    let client = Client::builder()
        .timeout(Duration::from_secs(3))
        .connect_timeout(Duration::from_secs(2))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .context("Unable to initialize HTTP client")?;

    let mut presets = preset_catalog(detected_vram_mb);
    match client.get(format!("{}/api/tags", endpoint)).send().await {
        Ok(resp) if resp.status().is_success() => {
            let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
            let mut installed_models = Vec::new();
            if let Some(models) = body.get("models").and_then(Value::as_array) {
                for m in models {
                    let name = m
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let size = m.get("size").and_then(Value::as_u64).unwrap_or(0);
                    if !name.is_empty() {
                        installed_models.push(LocalVlmModelInfo {
                            name: name.clone(),
                            size_bytes: size,
                        });
                    }
                }
            }
            for preset in &mut presets {
                if let Some(found) = installed_models
                    .iter()
                    .find(|m| m.name == preset.id || m.name.starts_with(&format!("{}-", preset.id)))
                {
                    preset.installed = true;
                    preset.installed_size_bytes = found.size_bytes;
                }
                if installed_models
                    .iter()
                    .any(|m| m.name == preset.specialized_id)
                {
                    preset.specialized_installed = true;
                }
            }
            Ok(LocalVlmStatus {
                ollama_running: true,
                ollama_binary_found,
                endpoint,
                detected_vram_mb,
                recommended_vram_profile,
                installed_models,
                presets,
                error: None,
            })
        }
        Ok(resp) => Ok(LocalVlmStatus {
            ollama_running: false,
            ollama_binary_found,
            endpoint,
            detected_vram_mb,
            recommended_vram_profile,
            installed_models: Vec::new(),
            presets,
            error: Some(format!("Ollama 服务返回 HTTP {}", resp.status())),
        }),
        Err(_) => Ok(LocalVlmStatus {
            ollama_running: false,
            ollama_binary_found,
            endpoint,
            detected_vram_mb,
            recommended_vram_profile,
            installed_models: Vec::new(),
            presets,
            error: None,
        }),
    }
}

pub async fn pull_enhanced_model(
    db: &crate::db::Database,
    app: &AppHandle,
    model_tag: &str,
) -> Result<()> {
    let tag = model_tag.trim();
    let Some(preset) = find_preset(tag).filter(|p| p.id == tag) else {
        bail!("不支持的增强模型标识: {tag}");
    };
    let saved_url = db.get_app_setting("ai_selection_base_url").ok().flatten();
    let endpoint = ollama_origin_from_base_url(saved_url.as_deref());

    let client = Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(3600))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .context("Unable to initialize download HTTP client")?;

    let _ = app.emit(
        "enhanced-model-progress",
        EnhancedModelProgress {
            model: preset.id.clone(),
            status: "正在连接本地 Ollama 服务...".to_string(),
            completed: 0,
            total: 0,
            percent: 0.0,
            done: false,
            error: None,
        },
    );

    let mut resp = client
        .post(format!("{}/api/pull", endpoint))
        .json(&json!({ "name": preset.id, "stream": true }))
        .send()
        .await
        .map_err(|_| {
            anyhow!("无法连接到本地 Ollama 服务 ({endpoint})，请先启动 Ollama 后重试")
        })?;

    if !resp.status().is_success() {
        let status = resp.status();
        let err = format!("下载请求失败: HTTP {status}");
        let _ = app.emit(
            "enhanced-model-progress",
            EnhancedModelProgress {
                model: preset.id.clone(),
                status: err.clone(),
                completed: 0,
                total: 0,
                percent: 0.0,
                done: true,
                error: Some(err.clone()),
            },
        );
        bail!("{err}");
    }

    let mut buffer = String::new();
    while let Some(chunk) = resp.chunk().await.context("读取模型下载流中断")? {
        buffer.push_str(&String::from_utf8_lossy(&chunk));
        while let Some(nl_pos) = buffer.find('\n') {
            let line = buffer[..nl_pos].trim().to_string();
            buffer.drain(..=nl_pos);
            if line.is_empty() {
                continue;
            }
            if let Ok(val) = serde_json::from_str::<Value>(&line) {
                if let Some(err_str) = val.get("error").and_then(Value::as_str) {
                    let _ = app.emit(
                        "enhanced-model-progress",
                        EnhancedModelProgress {
                            model: preset.id.clone(),
                            status: err_str.to_string(),
                            completed: 0,
                            total: 0,
                            percent: 0.0,
                            done: true,
                            error: Some(err_str.to_string()),
                        },
                    );
                    bail!("模型下载失败: {err_str}");
                }
                let status = val
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("downloading")
                    .to_string();
                let completed = val.get("completed").and_then(Value::as_u64).unwrap_or(0);
                let total = val.get("total").and_then(Value::as_u64).unwrap_or(0);
                let percent = if total > 0 {
                    ((completed as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
                } else if status == "success" {
                    100.0
                } else {
                    0.0
                };
                let is_done = status == "success";
                let _ = app.emit(
                    "enhanced-model-progress",
                    EnhancedModelProgress {
                        model: preset.id.clone(),
                        status,
                        completed,
                        total,
                        percent,
                        done: is_done,
                        error: None,
                    },
                );
            }
        }
    }

    Ok(())
}

/// 通过 Ollama 原生 POST /api/create 一键派生摄影选片专精模型（零额外磁盘占用，固化 4GB+ 显存安全参数与 Rubric）
pub async fn create_specialized_vlm_profile(
    db: &crate::db::Database,
    base_model_tag: &str,
    vram_profile: Option<&str>,
) -> Result<String> {
    let tag = base_model_tag.trim();
    let Some(preset) = find_preset(tag).filter(|p| p.id == tag) else {
        bail!("不支持定制非预设模型: {tag}");
    };
    let saved_url = db.get_app_setting("ai_selection_base_url").ok().flatten();
    let endpoint = ollama_origin_from_base_url(saved_url.as_deref());
    let saved_vram = db
        .get_app_setting("ai_vram_profile")
        .ok()
        .flatten()
        .unwrap_or_else(|| "auto".to_string());
    let params = runtime_params_for_profile(
        vram_profile.unwrap_or(saved_vram.as_str()),
        detect_gpu_vram_mb(),
    );

    let client = Client::builder()
        .timeout(Duration::from_secs(60))
        .connect_timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .context("Unable to initialize HTTP client")?;

    let payload = json!({
        "model": preset.specialized_id,
        "from": preset.id,
        "system": culling_system_prompt(true),
        "parameters": {
            "temperature": 0.1,
            "top_p": 0.85,
            "num_ctx": params.num_ctx,
            "num_predict": params.num_predict
        },
        "stream": false
    });

    let resp = client
        .post(format!("{}/api/create", endpoint))
        .json(&payload)
        .send()
        .await
        .map_err(|_| anyhow!("无法连接到本地 Ollama ({endpoint})，请先启动 Ollama"))?;

    if !resp.status().is_success() {
        bail!("创建专精模型失败: HTTP {}", resp.status());
    }

    Ok(preset.specialized_id)
}

pub async fn delete_enhanced_model(db: &crate::db::Database, model_tag: &str) -> Result<()> {
    let tag = model_tag.trim();
    if find_preset(tag).is_none() {
        bail!("不支持删除非预设模型: {tag}");
    }
    let saved_url = db.get_app_setting("ai_selection_base_url").ok().flatten();
    let endpoint = ollama_origin_from_base_url(saved_url.as_deref());

    let client = Client::builder()
        .timeout(Duration::from_secs(30))
        .connect_timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .context("Unable to initialize HTTP client")?;

    let resp = client
        .delete(format!("{}/api/delete", endpoint))
        .json(&json!({ "name": tag }))
        .send()
        .await
        .context("连接本地 Ollama 删除模型失败")?;

    if !resp.status().is_success() {
        bail!("删除模型失败: HTTP {}", resp.status());
    }
    Ok(())
}

pub async fn test_connection(db: &crate::db::Database) -> Result<String> {
    let settings = load_settings(db)?;
    if settings.base_url.is_empty() || settings.model.is_empty() {
        bail!("Set the Base URL and model first");
    }
    let key_opt = optional_api_key(&settings.base_url)?;
    let client = http_client()?;
    let url = if is_ollama_url(&settings.base_url) {
        format!("{}/api/tags", ollama_origin_from_base_url(Some(&settings.base_url)))
    } else {
        format!("{}/models", settings.base_url)
    };
    let mut req = client.get(url);
    if let Some(ref key) = key_opt {
        req = req.bearer_auth(key);
    }
    let response = req.send().await.context("AI provider connection failed")?;
    if !response.status().is_success() {
        let status = response.status();
        bail!("Provider returned HTTP {status}");
    }
    if settings.is_local_endpoint {
        let params = runtime_params_for_profile(&settings.vram_profile, settings.detected_vram_mb);
        Ok(format!(
            "已连接本地增强服务 ({}) · 档位 {} (batch={}, {}px, ctx={})",
            settings.model, params.profile, params.batch_size, params.max_edge, params.num_ctx
        ))
    } else {
        Ok(format!("Connected to {}", settings.base_url))
    }
}

struct PreparedPhotoInput {
    text: String,
    data_url: String,
    raw_b64: String,
    guard: Option<FusionPhysicsGuard>,
}

#[derive(Debug, Clone, Copy, Default)]
struct FusionPhysicsGuard {
    any_eye_closed: bool,
    best_eye_focus: Option<u8>,
    clipped_high_pct: f32,
    crushed_low_pct: f32,
}

fn compute_exposure_histogram_stats(img: &image::DynamicImage) -> (f32, f32, f32) {
    let gray = img
        .resize_exact(128, 128, FilterType::Triangle)
        .to_luma8();
    let raw = gray.as_raw();
    let total = raw.len().max(1) as f32;
    let mut clipped = 0usize;
    let mut crushed = 0usize;
    let mut hist = [0u32; 256];
    for &v in raw {
        hist[v as usize] += 1;
        if v >= 248 {
            clipped += 1;
        } else if v <= 6 {
            crushed += 1;
        }
    }
    let find_pct = |pct: f32| -> u8 {
        let target = (total * pct) as u32;
        let mut acc = 0u32;
        for (i, &c) in hist.iter().enumerate() {
            acc += c;
            if acc >= target {
                return i as u8;
            }
        }
        255
    };
    let dr = (find_pct(0.95) as f32 - find_pct(0.05) as f32) / 255.0 * 100.0;
    (
        (clipped as f32 / total) * 100.0,
        (crushed as f32 / total) * 100.0,
        dr,
    )
}

/// 确定性物理防误选校准：避免小参数 VLM (2B/3B) 忽略提示词将闭眼或严重脱焦照片判为 pick
fn apply_fusion_physics_guard(results: &mut [AiPhotoResult], chunk: &[PhotoGroup], inputs: &[PreparedPhotoInput]) {
    for r in results.iter_mut() {
        let Some(pos) = chunk.iter().position(|p| p.id == r.id) else {
            continue;
        };
        let Some(ref g) = inputs[pos].guard else {
            continue;
        };
        if g.any_eye_closed && (r.score > 52 || r.recommendation == "pick") {
            r.score = r.score.min(52);
            r.recommendation = if r.score < 40 {
                "reject".to_string()
            } else {
                "review".to_string()
            };
            r.suggested_rating = score_to_rating(r.score);
            r.suggested_flag = if r.recommendation == "reject" { -1 } else { 0 };
            let note = "本地防误选校准: 检测到疑似闭眼/眨眼".to_string();
            if !r.reasons.iter().any(|x| x.contains("防误选")) && r.reasons.len() < 4 {
                r.reasons.push(note);
            }
        } else if let Some(eye_f) = g.best_eye_focus {
            if eye_f < 45 && (r.score > 55 || r.recommendation == "pick") {
                r.score = r.score.min(55);
                r.recommendation = if eye_f < 32 {
                    "reject".to_string()
                } else {
                    "review".to_string()
                };
                r.suggested_rating = score_to_rating(r.score);
                r.suggested_flag = if r.recommendation == "reject" { -1 } else { 0 };
                let note = format!("本地防误选校准: 主眼锐度偏低({eye_f}/100)");
                if !r.reasons.iter().any(|x| x.contains("防误选")) && r.reasons.len() < 4 {
                    r.reasons.push(note);
                }
            }
        }
        if (g.clipped_high_pct >= 28.0 || g.crushed_low_pct >= 45.0) && r.score > 78 {
            r.score = 78;
            r.suggested_rating = score_to_rating(r.score);
        }
    }
}

async fn send_culling_request(
    client: &Client,
    settings: &AiSelectionSettings,
    key_opt: Option<&str>,
    items: &[PreparedPhotoInput],
    params: Option<VramRuntimeParams>,
) -> Result<Value> {
    let sys_prompt = culling_system_prompt(settings.dual_model_fusion);

    if is_ollama_url(&settings.base_url) {
        let rt = params.unwrap_or_else(|| {
            runtime_params_for_profile(&settings.vram_profile, settings.detected_vram_mb)
        });
        let origin = ollama_origin_from_base_url(Some(&settings.base_url));
        let user_text = items
            .iter()
            .map(|it| it.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let images: Vec<&str> = items.iter().map(|it| it.raw_b64.as_str()).collect();
        let req_body = json!({
            "model": settings.model,
            "stream": false,
            "format": culling_json_schema(),
            "keep_alive": "5m",
            "options": {
                "temperature": 0.1,
                "top_p": 0.85,
                "num_ctx": rt.num_ctx,
                "num_predict": rt.num_predict
            },
            "messages": [
                { "role": "system", "content": sys_prompt },
                { "role": "user", "content": user_text, "images": images }
            ]
        });
        let resp = client
            .post(format!("{}/api/chat", origin))
            .json(&req_body)
            .send()
            .await
            .context("本地 Ollama 推理请求失败")?;
        let status = resp.status();
        let body: Value = resp.json().await.context("Ollama 返回了无效 JSON")?;
        if !status.is_success() {
            bail!("Ollama returned HTTP {status}");
        }
        return Ok(body);
    }

    // Cloud or custom OpenAI-compatible server (LM Studio / llama.cpp / vLLM / OpenAI)
    let mut content = Vec::with_capacity(items.len() * 2);
    for it in items {
        content.push(json!({ "type": "text", "text": it.text }));
        content.push(json!({ "type": "image_url", "image_url": { "url": it.data_url, "detail": "low" } }));
    }
    let request = json!({
        "model": settings.model,
        "temperature": 0.1,
        "messages": [
            { "role": "system", "content": sys_prompt },
            { "role": "user", "content": content }
        ]
    });
    let mut req = client
        .post(format!("{}/chat/completions", settings.base_url))
        .json(&request);
    if let Some(key) = key_opt {
        req = req.bearer_auth(key);
    }
    let response = req.send().await.context("AI provider request failed")?;
    let status = response.status();
    let body: Value = response.json().await.context("Provider returned invalid JSON")?;
    if !status.is_success() {
        bail!("Provider returned HTTP {status}");
    }
    Ok(body)
}

pub async fn rank_photos(
    db: &crate::db::Database,
    app: &AppHandle,
    photos: Vec<PhotoGroup>,
) -> Result<()> {
    if photos.is_empty() {
        bail!("Select at least one photo to analyze");
    }
    if photos.len() > 500 {
        bail!("Analyze at most 500 photos per run");
    }
    let settings = load_settings(db)?;
    if !settings.enabled {
        bail!("Enable AI selection in Settings first");
    }
    if settings.base_url.is_empty() || settings.model.is_empty() {
        bail!("Set the Base URL and model first");
    }
    let key_opt = optional_api_key(&settings.base_url)?;
    let client = http_client()?;

    let local_params = if settings.is_local_endpoint {
        Some(runtime_params_for_profile(
            &settings.vram_profile,
            settings.detected_vram_mb,
        ))
    } else {
        None
    };
    let batch_size = local_params.map(|p| p.batch_size).unwrap_or(CLOUD_BATCH_SIZE);
    let max_edge = local_params.map(|p| p.max_edge).unwrap_or(CLOUD_MAX_EDGE);

    let total = photos.len();
    let batches = total.div_ceil(batch_size);
    let mut completed = 0usize;

    let saved_backend = db.get_app_setting("compute_backend").ok().flatten();
    let compute_backend = ComputeBackend::from_str_opt(saved_backend.as_deref());
    let use_fusion = settings.dual_model_fusion;

    for (batch_index, chunk) in photos.chunks(batch_size).enumerate() {
        let photo_batch = chunk.to_vec();
        let inputs = tokio::task::spawn_blocking(move || {
            let mut list = Vec::with_capacity(photo_batch.len());
            for photo in &photo_batch {
                list.push(photo_input(photo, use_fusion, compute_backend, max_edge)?);
            }
            Ok::<_, anyhow::Error>(list)
        })
        .await
        .context("AI preview task failed")??;

        let batch_res = async {
            let body =
                send_culling_request(&client, &settings, key_opt.as_deref(), &inputs, local_params)
                    .await?;
            match parse_results(&body, chunk) {
                Ok(r) => Ok(r),
                Err(batch_err) if chunk.len() > 1 => {
                    // Fallback: retry item-by-item so one malformed multi-image reply doesn't kill the whole batch
                    log::warn!("Batch parse failed ({batch_err}), retrying single-image...");
                    let mut recovered = Vec::with_capacity(chunk.len());
                    for (p, inp) in chunk.iter().zip(inputs.iter()) {
                        let single_body = send_culling_request(
                            &client,
                            &settings,
                            key_opt.as_deref(),
                            std::slice::from_ref(inp),
                            local_params,
                        )
                        .await?;
                        let mut one = parse_results(&single_body, std::slice::from_ref(p))?;
                        recovered.append(&mut one);
                    }
                    Ok(recovered)
                }
                Err(e) => Err(e),
            }
        }
        .await;

        let results = match batch_res {
            Ok(mut results) => {
                if use_fusion {
                    apply_fusion_physics_guard(&mut results, chunk, &inputs);
                }
                completed += results.len();
                results
            }
            Err(error) => {
                let _ = app.emit(
                    "ai-selection-progress",
                    AiBatchProgress {
                        completed,
                        total,
                        batch: batch_index + 1,
                        batches,
                        results: Vec::new(),
                        error: Some(format!("{error:#}")),
                        finished: true,
                    },
                );
                return Err(error);
            }
        };
        let finished = batch_index + 1 == batches;
        let _ = app.emit(
            "ai-selection-progress",
            AiBatchProgress {
                completed,
                total,
                batch: batch_index + 1,
                batches,
                results,
                error: None,
                finished,
            },
        );
    }
    Ok(())
}

fn http_client() -> Result<Client> {
    Client::builder()
        .timeout(Duration::from_secs(180))
        .connect_timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .context("Unable to initialize HTTP client")
}

fn format_exif_hint(exif: &crate::models::ExifSummary) -> String {
    let mut parts = Vec::new();
    if let Some(ref f) = exif.aperture {
        parts.push(f.clone());
    }
    if let Some(ref s) = exif.shutter_speed {
        parts.push(s.clone());
    }
    if let Some(iso) = exif.iso {
        parts.push(format!("ISO{iso}"));
    }
    if let Some(ref fl) = exif.focal_length {
        parts.push(fl.clone());
    }
    parts.join(" ")
}

fn photo_input(
    photo: &PhotoGroup,
    use_fusion: bool,
    compute_backend: ComputeBackend,
    max_edge: u32,
) -> Result<PreparedPhotoInput> {
    let path = photo
        .std_image
        .as_ref()
        .or(photo.raw_image.as_ref())
        .ok_or_else(|| anyhow!("Photo has no readable image path"))?;
    let (raw_b64, metrics_hint, guard) =
        make_thumbnail_and_metrics(path, use_fusion, compute_backend, max_edge, photo.exif.as_ref())
            .or_else(|_| {
                photo
                    .raw_image
                    .as_deref()
                    .filter(|raw| Some(*raw) != photo.std_image.as_deref())
                    .ok_or_else(|| anyhow!("No alternative preview available"))
                    .and_then(|alt| {
                        make_thumbnail_and_metrics(
                            alt,
                            use_fusion,
                            compute_backend,
                            max_edge,
                            photo.exif.as_ref(),
                        )
                    })
            })
            .context("Unable to prepare a photo preview for AI")?;

    let text = if let Some(hint) = metrics_hint {
        format!(
            "Photo id: {}. Filename: {}. Existing rating: {}. {}",
            photo.id, photo.base_name, photo.rating, hint
        )
    } else {
        format!(
            "Photo id: {}. Filename: {}. Existing rating: {}.",
            photo.id, photo.base_name, photo.rating
        )
    };

    Ok(PreparedPhotoInput {
        text,
        data_url: format!("data:image/jpeg;base64,{raw_b64}"),
        raw_b64,
        guard,
    })
}

fn build_fusion_telemetry_hint(
    image: &image::DynamicImage,
    compute_backend: ComputeBackend,
    exif: Option<&crate::models::ExifSummary>,
) -> (String, FusionPhysicsGuard) {
    let feat = NpuEngine::analyze_image(image, compute_backend);
    let (clipped_high_pct, crushed_low_pct, dynamic_range) = compute_exposure_histogram_stats(image);
    let mut guard = FusionPhysicsGuard {
        any_eye_closed: false,
        best_eye_focus: None,
        clipped_high_pct,
        crushed_low_pct,
    };

    let mut notes = vec![format!(
        "highres_sharpness={:.1}/100, exposure={:.1}/100, ai_quality={}/100, scene={}, highlight_clip={:.1}%, shadow_crush={:.1}%, dynamic_range={:.0}%",
        feat.sharpness_score,
        feat.exposure_score,
        feat.quality_score,
        feat.scene_tag,
        clipped_high_pct,
        crushed_low_pct,
        dynamic_range
    )];

    #[cfg(has_proprietary_ai)]
    {
        let faces = crate::npu_engine::ort_runtime::detect_faces_yunet(image, compute_backend);
        if !faces.is_empty() {
            let mut best_eye = 0u8;
            let mut worst_eye = 100u8;
            let mut any_closed = false;
            for f in &faces {
                best_eye = best_eye
                    .max(f.left_eye_sharpness)
                    .max(f.right_eye_sharpness);
                worst_eye = worst_eye
                    .min(f.left_eye_sharpness)
                    .min(f.right_eye_sharpness);
                if !f.left_eye_open || !f.right_eye_open {
                    any_closed = true;
                }
            }
            guard.any_eye_closed = any_closed;
            guard.best_eye_focus = Some(best_eye);
            notes.push(format!(
                "faces={}, best_eye_focus={}/100, worst_eye_focus={}/100, eye_closed={}",
                faces.len(),
                best_eye,
                worst_eye,
                any_closed
            ));
            if any_closed {
                notes.push("RISK: 检测到疑似闭眼或眨眼，请谨慎留用".to_string());
            } else if best_eye < 45 {
                notes.push("RISK: 主眼严重跑焦(<45)，不建议高分留用".to_string());
            }
        }
    }

    if let Some(ex) = exif {
        let ex_str = format_exif_hint(ex);
        if !ex_str.is_empty() {
            notes.push(format!("exif={ex_str}"));
        }
    }

    (format!("Local AI Telemetry: {}.", notes.join(", ")), guard)
}

fn make_thumbnail_and_metrics(
    path: &Path,
    use_fusion: bool,
    compute_backend: ComputeBackend,
    max_edge: u32,
    exif: Option<&crate::models::ExifSummary>,
) -> Result<(String, Option<String>, Option<FusionPhysicsGuard>)> {
    let bytes = ImageDecoder::extract_preview_bytes(path)
        .or_else(|_| ImageDecoder::extract_thumbnail_bytes(path))
        .with_context(|| format!("Unable to read preview for {}", path.display()))?;

    #[cfg(has_proprietary_ai)]
    let mut image = crate::npu_engine::ort_runtime::load_oriented_image_from_bytes(&bytes)
        .ok_or_else(|| anyhow!("Unable to decode photo preview"))?;
    #[cfg(not(has_proprietary_ai))]
    let mut image = {
        let mut reader = image::ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .context("Unable to identify photo preview format")?;
        reader.limits(image::Limits::default());
        reader.decode().context("Unable to decode photo preview")?
    };

    let (metrics_hint, guard) = if use_fusion {
        let (h, g) = build_fusion_telemetry_hint(&image, compute_backend, exif);
        (Some(h), Some(g))
    } else {
        (None, None)
    };

    if image.width().max(image.height()) > max_edge {
        let ratio = max_edge as f64 / image.width().max(image.height()) as f64;
        image = image.resize(
            (image.width() as f64 * ratio).round() as u32,
            (image.height() as f64 * ratio).round() as u32,
            FilterType::Triangle,
        );
    }
    let mut output = Cursor::new(Vec::new());
    image
        .write_to(&mut output, ImageFormat::Jpeg)
        .context("Unable to encode AI preview")?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(output.into_inner());
    Ok((encoded, metrics_hint, guard))
}

fn strip_think_and_fences(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    // Strip <think>...</think> emitted by reasoning models like Qwen3
    while let Some(start) = s.find("<think>") {
        if let Some(end_rel) = s[start..].find("</think>") {
            let end = start + end_rel + "</think>".len();
            s.replace_range(start..end, "");
        } else {
            break;
        }
    }
    let mut clean = s.trim();
    if clean.starts_with("```") {
        if let Some(pos) = clean.find('\n') {
            clean = &clean[pos + 1..];
        }
    }
    if let Some(pos) = clean.rfind("```") {
        clean = &clean[..pos];
    }
    let trimmed = clean.trim();
    // Extract outer JSON object if extra commentary slipped around it
    if let (Some(lb), Some(rb)) = (trimmed.find('{'), trimmed.rfind('}')) {
        if rb > lb {
            return trimmed[lb..=rb].to_string();
        }
    }
    trimmed.to_string()
}

fn parse_results(body: &Value, photos: &[PhotoGroup]) -> Result<Vec<AiPhotoResult>> {
    // Support both OpenAI-compat (/choices/0/message/content) and Ollama native (/message/content)
    let text = body
        .pointer("/choices/0/message/content")
        .or_else(|| body.pointer("/message/content"))
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("Provider response does not contain a text result"))?;

    let clean_text = strip_think_and_fences(text);
    let content: Value =
        serde_json::from_str(&clean_text).context("AI result was not valid JSON")?;
    let rows = content
        .get("results")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("AI result does not contain a results list"))?;
    let allowed: std::collections::HashSet<&str> =
        photos.iter().map(|photo| photo.id.as_str()).collect();
    let mut results = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for row in rows {
        let id = row
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("AI result has a missing photo id"))?;
        if !allowed.contains(id) {
            bail!("AI returned an unknown photo id");
        }
        if !seen.insert(id) {
            bail!("AI returned a duplicate photo id");
        }
        let score = row
            .get("score")
            .and_then(Value::as_u64)
            .filter(|score| *score <= 100)
            .ok_or_else(|| anyhow!("AI result has an invalid score"))? as u8;
        let recommendation = row
            .get("recommendation")
            .and_then(Value::as_str)
            .unwrap_or("review");
        let (suggested_rating, suggested_flag, recommendation) = match recommendation {
            "pick" => (score_to_rating(score), 1, "pick"),
            "reject" => (score_to_rating(score), -1, "reject"),
            _ => (score_to_rating(score), 0, "review"),
        };
        let reasons = row
            .get("reasons")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .take(4)
                    .map(|s| s.chars().take(140).collect())
                    .collect()
            })
            .unwrap_or_default();
        results.push(AiPhotoResult {
            id: id.to_string(),
            score,
            recommendation: recommendation.to_string(),
            reasons,
            suggested_rating,
            suggested_flag,
        });
    }
    if results.len() != photos.len() {
        bail!("AI returned {} of {} photo results", results.len(), photos.len());
    }
    Ok(results)
}

fn score_to_rating(score: u8) -> u8 {
    match score {
        0..=19 => 0,
        20..=39 => 1,
        40..=59 => 2,
        60..=74 => 3,
        75..=89 => 4,
        _ => 5,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_mapping_is_bounded_and_monotonic() {
        assert_eq!(score_to_rating(0), 0);
        assert_eq!(score_to_rating(39), 1);
        assert_eq!(score_to_rating(40), 2);
        assert_eq!(score_to_rating(75), 4);
        assert_eq!(score_to_rating(100), 5);
    }

    #[test]
    fn local_url_detection_allows_keyless_ollama() {
        assert!(is_local_url("http://127.0.0.1:11434/v1"));
        assert!(is_ollama_url("http://127.0.0.1:11434/v1"));
        assert!(is_local_url("http://localhost:1234/v1"));
        assert!(!is_ollama_url("http://localhost:1234/v1"));
        assert!(!is_local_url("https://api.openai.com/v1"));
        assert!(find_preset("qwen3-vl:2b").is_some());
        assert!(find_preset("qwen2.5vl:3b").is_some());
        assert!(find_preset("qwen3-vl:4b").is_some());
        assert!(find_preset("gemma3:4b").is_some());
        assert!(find_preset("arbitrary:tag").is_none());
    }

    #[test]
    fn vram_profile_selects_safe_4gb_defaults() {
        let p4 = runtime_params_for_profile("auto", 4096);
        assert_eq!(p4.profile, "low_4gb");
        assert_eq!(p4.batch_size, 1);
        assert_eq!(p4.max_edge, 640);
        assert_eq!(p4.num_ctx, 2048);

        let p_unknown = runtime_params_for_profile("auto", 0);
        assert_eq!(p_unknown.profile, "low_4gb");

        let p6 = runtime_params_for_profile("auto", 6144);
        assert_eq!(p6.profile, "balanced_6gb");

        let p12 = runtime_params_for_profile("auto", 12288);
        assert_eq!(p12.profile, "high_12gb");
    }

    #[test]
    fn strip_think_tags_and_parse_ollama_native_payload() {
        let raw = json!({
            "message": {
                "content": "<think>checking focus...</think>\n```json\n{\"results\":[{\"id\":\"p1\",\"score\":88,\"recommendation\":\"pick\",\"reasons\":[\"眼神锐利\",\"构图干净\"],\"suggestedRating\":4,\"suggestedFlag\":1}]}\n```"
            }
        });
        let p = PhotoGroup::new("p1".into(), "DSC0001".into(), std::path::PathBuf::from("."));
        let parsed = parse_results(&raw, &[p]).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].score, 88);
        assert_eq!(parsed[0].recommendation, "pick");
        assert_eq!(parsed[0].suggested_flag, 1);
    }

    #[test]
    fn fusion_physics_guard_blocks_closed_eye_and_soft_picks() {
        let p1 = PhotoGroup::new("p1".into(), "A".into(), std::path::PathBuf::from("."));
        let p2 = PhotoGroup::new("p2".into(), "B".into(), std::path::PathBuf::from("."));
        let inputs = vec![
            PreparedPhotoInput {
                text: String::new(),
                data_url: String::new(),
                raw_b64: String::new(),
                guard: Some(FusionPhysicsGuard {
                    any_eye_closed: true,
                    best_eye_focus: Some(80),
                    clipped_high_pct: 1.0,
                    crushed_low_pct: 1.0,
                }),
            },
            PreparedPhotoInput {
                text: String::new(),
                data_url: String::new(),
                raw_b64: String::new(),
                guard: Some(FusionPhysicsGuard {
                    any_eye_closed: false,
                    best_eye_focus: Some(28),
                    clipped_high_pct: 1.0,
                    crushed_low_pct: 1.0,
                }),
            },
        ];
        let mut results = vec![
            AiPhotoResult {
                id: "p1".into(),
                score: 88,
                recommendation: "pick".into(),
                reasons: vec!["构图不错".into()],
                suggested_rating: 4,
                suggested_flag: 1,
            },
            AiPhotoResult {
                id: "p2".into(),
                score: 82,
                recommendation: "pick".into(),
                reasons: vec!["光线不错".into()],
                suggested_rating: 4,
                suggested_flag: 1,
            },
        ];
        apply_fusion_physics_guard(&mut results, &[p1, p2], &inputs);
        assert!(results[0].score <= 52);
        assert_ne!(results[0].recommendation, "pick");
        assert!(results[0].reasons.iter().any(|x| x.contains("防误选")));
        assert!(results[1].score <= 55);
        assert_eq!(results[1].recommendation, "reject");
    }
}
