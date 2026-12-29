use anyhow::{anyhow, bail, Context, Result};
use keyring::Entry;
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, UdpSocket};
use std::path::Path;
use std::time::{Duration, Instant};

use crate::db::Database;

const NAS_KEYRING_SERVICE: &str = "com.photoselect.desktop.nas";
const SMB_PORT: u16 = 445;
const SCAN_TIMEOUT_MS: u64 = 300;
const SCAN_CONCURRENCY: usize = 64;
const NETWORK_DEVICES_SETTING_KEY: &str = "network_devices";

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkDevice {
    pub id: String,
    pub name: String,
    pub host: String,
    pub share: String,
    pub path: String,
    pub username: String,
    pub has_password: bool,
    pub protocol: String, // "smb" | "mount"
    pub last_connected_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveNetworkDeviceInput {
    pub id: Option<String>,
    pub name: String,
    pub host: String,
    pub share: Option<String>,
    pub custom_path: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub clear_password: Option<bool>,
    pub protocol: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredNas {
    pub ip: String,
    pub port: u16,
    pub latency_ms: u64,
    pub suggested_path: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSubnetInfo {
    pub local_ip: String,
    pub prefix: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkShareInfo {
    pub name: String,
    pub path: String,
    pub comment: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkConnectionResult {
    pub ok: bool,
    pub accessible: bool,
    pub path: String,
    pub message: String,
    pub sample_entries: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredNetworkDevice {
    id: String,
    name: String,
    host: String,
    share: String,
    path: String,
    username: String,
    protocol: String,
    last_connected_at: Option<String>,
}

fn keyring_entry(device_id: &str) -> Result<Entry> {
    Entry::new(NAS_KEYRING_SERVICE, device_id).context("无法访问系统凭据库")
}

fn has_saved_password(device_id: &str) -> bool {
    keyring_entry(device_id)
        .and_then(|e| e.get_password().map_err(Into::into))
        .map(|v| !v.is_empty())
        .unwrap_or(false)
}

fn get_saved_password(device_id: &str) -> Option<String> {
    keyring_entry(device_id)
        .and_then(|e| e.get_password().map_err(Into::into))
        .ok()
        .filter(|v| !v.is_empty())
}

fn save_password(device_id: &str, password: &str) -> Result<()> {
    keyring_entry(device_id)?
        .set_password(password)
        .context("保存 NAS 密码至系统凭据库失败")
}

fn delete_password(device_id: &str) {
    if let Ok(entry) = keyring_entry(device_id) {
        let _ = entry.delete_credential();
    }
}

fn load_stored_devices(db: &Database) -> Result<Vec<StoredNetworkDevice>> {
    if let Some(raw) = db.get_app_setting(NETWORK_DEVICES_SETTING_KEY)? {
        let list: Vec<StoredNetworkDevice> = serde_json::from_str(&raw).unwrap_or_default();
        return Ok(list);
    }
    Ok(Vec::new())
}

fn persist_stored_devices(db: &Database, list: &[StoredNetworkDevice]) -> Result<()> {
    let serialized = serde_json::to_string(list)?;
    db.set_app_setting(NETWORK_DEVICES_SETTING_KEY, &serialized)
}

/// 严格校验主机名或 IPv4 地址，避免参数注入
pub fn validate_host(raw: &str) -> Result<String> {
    let trimmed = raw
        .trim()
        .trim_start_matches("smb://")
        .trim_start_matches("\\\\")
        .trim_start_matches("//");
    let host = trimmed
        .split(&['/', '\\', ':'][..])
        .next()
        .unwrap_or("")
        .trim();

    if host.is_empty() || host.len() > 253 {
        bail!("主机地址不能为空或过长");
    }
    if host.starts_with('-') || host.starts_with('.') {
        bail!("主机地址格式不合法: {}", host);
    }
    if !host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
    {
        bail!("主机地址包含非法字符: {}", host);
    }
    Ok(host.to_string())
}

/// 严格校验共享名（不允许路径穿越或控制字符）
pub fn validate_share(raw: &str) -> Result<String> {
    let share = raw.trim().trim_matches(|c| c == '/' || c == '\\');
    if share.is_empty() {
        return Ok(String::new());
    }
    if share.starts_with('-')
        || share.contains("..")
        || share.chars().any(|c| c.is_control() || matches!(c, '*' | '?' | '"' | '<' | '>' | '|'))
    {
        bail!("共享目录名不合法: {}", raw);
    }
    Ok(share.to_string())
}

/// 严格校验 /24 网段前缀，例如 "192.168.1"
pub fn validate_subnet_prefix(raw: &str) -> Result<String> {
    let cleaned = raw.trim().trim_end_matches('.');
    let parts: Vec<&str> = cleaned.split('.').collect();
    if parts.len() != 3 {
        bail!("网段前缀格式应为三段 IPv4，例如 192.168.1");
    }
    let mut octets = Vec::with_capacity(3);
    for p in parts {
        let num: u8 = p
            .parse()
            .map_err(|_| anyhow!("网段前缀格式无效: {}", raw))?;
        octets.push(num.to_string());
    }
    Ok(octets.join("."))
}

/// 根据 host / share / custom_path 生成标准化可访问路径
pub fn build_target_path(host: &str, share: &str, custom_path: Option<&str>) -> String {
    if let Some(cp) = custom_path.map(str::trim).filter(|s| !s.is_empty()) {
        return cp.to_string();
    }
    let share_clean = share.trim().trim_matches(|c| c == '/' || c == '\\');
    #[cfg(target_os = "windows")]
    {
        if share_clean.is_empty() {
            format!("\\\\{}", host)
        } else {
            let win_share = share_clean.replace('/', "\\");
            format!("\\\\{}\\{}", host, win_share)
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        if share_clean.is_empty() {
            format!("smb://{}", host)
        } else {
            let posix_share = share_clean.replace('\\', "/");
            format!("smb://{}/{}", host, posix_share)
        }
    }
}

/// 自动探测当前主机局域网 IPv4 地址与 /24 网段前缀（不发送任何网络包）
pub fn detect_local_subnet() -> Result<LocalSubnetInfo> {
    let socket = UdpSocket::bind("0.0.0.0:0").context("创建探测 Socket 失败")?;
    socket
        .connect("8.8.8.8:80")
        .or_else(|_| socket.connect("192.168.1.1:80"))
        .or_else(|_| socket.connect("10.0.0.1:80"))
        .context("无法自动探测本地局域网网段，请手动输入网段前缀（如 192.168.1）")?;
    let local_addr = socket.local_addr().context("获取本地 IP 失败")?;
    match local_addr.ip() {
        IpAddr::V4(ip) if !ip.is_loopback() => {
            let octets = ip.octets();
            Ok(LocalSubnetInfo {
                local_ip: ip.to_string(),
                prefix: format!("{}.{}.{}", octets[0], octets[1], octets[2]),
            })
        }
        _ => bail!("未检测到有效的局域网 IPv4 地址"),
    }
}

/// 并行扫描指定 /24 网段内开放 SMB 445 端口的 NAS / 共享主机
pub async fn discover_lan_nas_devices(
    subnet_prefix: Option<String>,
) -> Result<Vec<DiscoveredNas>> {
    let prefix = match subnet_prefix.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(p) => validate_subnet_prefix(p)?,
        None => detect_local_subnet()?.prefix,
    };

    let semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(SCAN_CONCURRENCY));
    let mut handles = Vec::with_capacity(254);

    for host_id in 1u8..=254u8 {
        let sem = semaphore.clone();
        let ip_str = format!("{}.{}", prefix, host_id);
        let ip: Ipv4Addr = match ip_str.parse() {
            Ok(v) => v,
            Err(_) => continue,
        };
        let handle = tokio::spawn(async move {
            let _permit = sem.acquire().await.ok()?;
            tokio::task::spawn_blocking(move || {
                let addr = SocketAddr::new(IpAddr::V4(ip), SMB_PORT);
                let start = Instant::now();
                let res = TcpStream::connect_timeout(&addr, Duration::from_millis(SCAN_TIMEOUT_MS));
                if res.is_ok() {
                    let latency_ms = start.elapsed().as_millis() as u64;
                    let ip_s = ip.to_string();
                    #[cfg(target_os = "windows")]
                    let suggested_path = format!("\\\\{}", ip_s);
                    #[cfg(not(target_os = "windows"))]
                    let suggested_path = format!("smb://{}", ip_s);
                    Some(DiscoveredNas {
                        ip: ip_s.clone(),
                        port: SMB_PORT,
                        latency_ms,
                        suggested_path,
                        label: format!("SMB 设备 ({})", ip_s),
                    })
                } else {
                    None
                }
            })
            .await
            .ok()
            .flatten()
        });
        handles.push(handle);
    }

    let mut found = Vec::new();
    for handle in handles {
        if let Ok(Some(item)) = handle.await {
            found.push(item);
        }
    }
    found.sort_by_key(|d| {
        d.ip.split('.')
            .filter_map(|p| p.parse::<u8>().ok())
            .collect::<Vec<_>>()
    });
    Ok(found)
}

/// 解析 Windows `net view \\host` 输出中的 Disk 共享列表
pub fn parse_net_view_shares(output: &str, host: &str) -> Vec<NetworkShareInfo> {
    let mut shares = Vec::new();
    let mut in_table = false;
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("---") {
            in_table = true;
            continue;
        }
        if !in_table {
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }
        // 遇到结束汇总行（如 "The command completed successfully." 或中文 "命令成功完成。"）停止
        if trimmed.contains("completed successfully") || trimmed.contains("命令成功完成") {
            break;
        }
        // 常见格式: "<share_name>   Disk   <comment>" 或中文 "<share_name>   磁盘   <comment>"
        let mut parts = trimmed.split_whitespace();
        let name = match parts.next() {
            Some(n) => n,
            None => continue,
        };
        let rest = trimmed[name.len()..].trim();
        if let Some(after_type) = rest
            .strip_prefix("Disk")
            .or_else(|| rest.strip_prefix("磁盘"))
        {
            // 排除默认管理共享 (如 C$, IPC$, ADMIN$)
            if name.ends_with('$') {
                continue;
            }
            shares.push(NetworkShareInfo {
                name: name.to_string(),
                path: format!("\\\\{}\\{}", host, name),
                comment: after_type.trim().to_string(),
            });
        }
    }
    shares
}

/// 解析 Linux `smbclient -N -L //host` 输出中的 Disk 共享列表
#[cfg_attr(target_os = "windows", allow(dead_code))]
pub fn parse_smbclient_shares(output: &str, host: &str) -> Vec<NetworkShareInfo> {
    let mut shares = Vec::new();
    let mut in_table = false;
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("Sharename") {
            in_table = true;
            continue;
        }
        if !in_table || trimmed.starts_with("---") {
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with("Reconnecting") || trimmed.starts_with("SMB1") {
            if !shares.is_empty() {
                break;
            }
            continue;
        }
        let cols: Vec<&str> = trimmed.split_whitespace().collect();
        if cols.len() >= 2 && cols[1].eq_ignore_ascii_case("Disk") {
            let name = cols[0];
            if name.ends_with('$') {
                continue;
            }
            let comment = if cols.len() > 2 {
                cols[2..].join(" ")
            } else {
                String::new()
            };
            shares.push(NetworkShareInfo {
                name: name.to_string(),
                path: format!("smb://{}/{}", host, name),
                comment,
            });
        }
    }
    shares
}

/// 枚举指定 NAS 主机上公开/当前会话可见的 SMB 共享目录
pub fn list_network_shares(host_raw: &str) -> Result<Vec<NetworkShareInfo>> {
    let host = validate_host(host_raw)?;

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let output = std::process::Command::new("net")
            .args(["view", &format!("\\\\{}", host)])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .context("调用系统 net view 命令失败")?;
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        if !output.status.success() {
            let err_text = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let hint = if err_text.is_empty() {
                "可能需要先填写共享名、用户名和密码进行认证连接".to_string()
            } else {
                err_text
            };
            bail!("无法列出 \\\\{} 的共享目录: {}", host, hint);
        }
        return Ok(parse_net_view_shares(&text, &host));
    }

    #[cfg(target_os = "linux")]
    {
        let output = std::process::Command::new("smbclient")
            .args(["-N", "-L", &format!("//{}", host)])
            .output()
            .map_err(|_| anyhow!("未检测到 smbclient，请直接输入已挂载路径（如 /mnt/nas/photos）或手动输入共享名"))?;
        if !output.status.success() {
            let err_text = String::from_utf8_lossy(&output.stderr).trim().to_string();
            bail!("无法列出 //{} 的共享目录: {}", host, err_text);
        }
        let text = String::from_utf8_lossy(&output.stdout);
        Ok(parse_smbclient_shares(&text, &host))
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = host;
        Ok(Vec::new())
    }
}

fn read_sample_subdirs(path: &Path) -> Vec<String> {
    let mut dirs = Vec::new();
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    if !name.starts_with('.') {
                        dirs.push(name.to_string());
                    }
                }
            }
            if dirs.len() >= 40 {
                break;
            }
        }
    }
    dirs.sort_by(|a, b| natord::compare(a, b));
    dirs
}

#[cfg(target_os = "linux")]
fn find_linux_gvfs_mount(host: &str, share: &str) -> Option<String> {
    let share_root = share
        .split('/')
        .next()
        .unwrap_or(share)
        .trim();
    let uid = std::env::var("UID").ok().or_else(|| {
        std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("Uid:"))
                    .and_then(|l| l.split_whitespace().nth(1))
                    .map(String::from)
            })
    })?;
    let gvfs_dir = format!("/run/user/{}/gvfs", uid);
    let entries = std::fs::read_dir(&gvfs_dir).ok()?;
    let host_l = host.to_ascii_lowercase();
    let share_l = share_root.to_ascii_lowercase();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name.contains(&format!("server={}", host_l)) && name.contains(&format!("share={}", share_l)) {
            let mut full = entry.path();
            if let Some((_, sub)) = share.split_once('/') {
                if !sub.is_empty() {
                    full = full.join(sub);
                }
            }
            if full.is_dir() {
                return Some(full.to_string_lossy().to_string());
            }
        }
    }
    None
}

/// 读取全部已保存的 NAS / 网络设备列表（密码绝不返回前端，仅返回 hasPassword）
pub fn list_network_devices(db: &Database) -> Result<Vec<NetworkDevice>> {
    let stored = load_stored_devices(db)?;
    Ok(stored
        .into_iter()
        .map(|d| {
            let has_password = has_saved_password(&d.id);
            NetworkDevice {
                id: d.id,
                name: d.name,
                host: d.host,
                share: d.share,
                path: d.path,
                username: d.username,
                has_password,
                protocol: d.protocol,
                last_connected_at: d.last_connected_at,
            }
        })
        .collect())
}

/// 保存或更新 NAS / 网络设备配置（密码写入 OS 凭据库 keyring）
pub fn save_network_device(
    db: &Database,
    input: SaveNetworkDeviceInput,
) -> Result<NetworkDevice> {
    let custom_path = input
        .custom_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let host_clean = if !input.host.trim().is_empty() {
        validate_host(&input.host)?
    } else if let Some(cp) = custom_path {
        // 允许只填写本地挂载路径或映射盘符（如 Z:\Photos 或 /mnt/nas）
        if cp.starts_with("\\\\") || cp.starts_with("smb://") {
            validate_host(cp)?
        } else {
            String::new()
        }
    } else {
        bail!("请填写 NAS 主机地址（IP/域名）或共享/挂载路径");
    };

    let share_clean = validate_share(input.share.as_deref().unwrap_or(""))?;
    let protocol = input
        .protocol
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| s == "smb" || s == "mount")
        .unwrap_or_else(|| {
            if custom_path.is_some() && !host_clean.is_empty() && custom_path.unwrap().starts_with("\\\\") {
                "smb".to_string()
            } else if custom_path.is_some() && host_clean.is_empty() {
                "mount".to_string()
            } else {
                "smb".to_string()
            }
        });

    let path = build_target_path(&host_clean, &share_clean, custom_path);
    if path.trim().is_empty() {
        bail!("无法生成有效的访问路径，请检查主机名、共享名或自定义路径");
    }

    let name = {
        let trimmed = input.name.trim();
        if !trimmed.is_empty() {
            trimmed.to_string()
        } else if !share_clean.is_empty() && !host_clean.is_empty() {
            format!("{} / {}", host_clean, share_clean)
        } else if !host_clean.is_empty() {
            host_clean.clone()
        } else {
            path.clone()
        }
    };

    let username = input.username.unwrap_or_default().trim().to_string();

    let mut list = load_stored_devices(db)?;
    let device_id = input
        .id
        .filter(|id| !id.trim().is_empty())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    if input.clear_password.unwrap_or(false) {
        delete_password(&device_id);
    } else if let Some(pw) = input.password.as_deref() {
        if !pw.is_empty() {
            save_password(&device_id, pw)?;
        }
    }

    let mut last_connected_at = None;
    if let Some(existing) = list.iter_mut().find(|d| d.id == device_id) {
        last_connected_at = existing.last_connected_at.clone();
        existing.name = name.clone();
        existing.host = host_clean.clone();
        existing.share = share_clean.clone();
        existing.path = path.clone();
        existing.username = username.clone();
        existing.protocol = protocol.clone();
    } else {
        list.push(StoredNetworkDevice {
            id: device_id.clone(),
            name: name.clone(),
            host: host_clean.clone(),
            share: share_clean.clone(),
            path: path.clone(),
            username: username.clone(),
            protocol: protocol.clone(),
            last_connected_at: None,
        });
    }

    persist_stored_devices(db, &list)?;

    Ok(NetworkDevice {
        id: device_id.clone(),
        name,
        host: host_clean,
        share: share_clean,
        path,
        username,
        has_password: has_saved_password(&device_id),
        protocol,
        last_connected_at,
    })
}

/// 删除已保存的 NAS / 网络设备并清除系统凭据库中的密码
pub fn delete_network_device(db: &Database, device_id: &str) -> Result<Vec<NetworkDevice>> {
    let mut list = load_stored_devices(db)?;
    list.retain(|d| d.id != device_id);
    persist_stored_devices(db, &list)?;
    delete_password(device_id);
    list_network_devices(db)
}

/// 测试并连接指定 NAS / 网络共享目录（可选使用已保存的 keyring 凭据）
pub fn connect_network_device(
    db: &Database,
    device_id: Option<&str>,
    host_raw: &str,
    share_raw: &str,
    custom_path_raw: Option<&str>,
    username_raw: Option<&str>,
    password_raw: Option<&str>,
) -> Result<NetworkConnectionResult> {
    let custom_path = custom_path_raw.map(str::trim).filter(|s| !s.is_empty());
    let host = if !host_raw.trim().is_empty() {
        validate_host(host_raw)?
    } else if let Some(cp) = custom_path {
        if cp.starts_with("\\\\") || cp.starts_with("smb://") {
            validate_host(cp)?
        } else {
            String::new()
        }
    } else {
        String::new()
    };
    let share = validate_share(share_raw)?;
    let target_path = build_target_path(&host, &share, custom_path);

    if target_path.trim().is_empty() {
        return Ok(NetworkConnectionResult {
            ok: false,
            accessible: false,
            path: String::new(),
            message: "请先输入 NAS 主机、共享名或挂载路径".to_string(),
            sample_entries: Vec::new(),
        });
    }

    let username = username_raw.unwrap_or("").trim().to_string();
    let effective_password = password_raw
        .filter(|p| !p.is_empty())
        .map(String::from)
        .or_else(|| device_id.and_then(get_saved_password));

    // Windows: 若提供了用户名和主机+共享，先调用 net use 建立 SMB 会话
    #[cfg(target_os = "windows")]
    if !host.is_empty() && !username.is_empty() {
        use std::os::windows::process::CommandExt;
        let unc_root = if !share.is_empty() {
            let root_share = share.split(&['\\', '/'][..]).next().unwrap_or(&share);
            format!("\\\\{}\\{}", host, root_share)
        } else {
            format!("\\\\{}", host)
        };
        let mut cmd = std::process::Command::new("net");
        cmd.arg("use").arg(&unc_root);
        if let Some(pw) = effective_password.as_deref() {
            cmd.arg(pw);
        }
        cmd.arg(format!("/user:{}", username));
        cmd.creation_flags(CREATE_NO_WINDOW);
        let output = cmd.output().context("调用系统 net use 认证失败")?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
            let detail = if !stderr.is_empty() { stderr } else { stdout };
            // 若错误提示已存在连接（1219 / 已连接），继续检查路径可读性
            if !Path::new(&target_path).is_dir() {
                return Ok(NetworkConnectionResult {
                    ok: false,
                    accessible: false,
                    path: target_path,
                    message: format!("SMB 认证失败: {}", detail),
                    sample_entries: Vec::new(),
                });
            }
        }
    }

    // 1. 直接检查本地/UNC/挂载路径是否可读
    let direct_path = Path::new(&target_path);
    if !target_path.starts_with("smb://") && direct_path.exists() && direct_path.is_dir() {
        let sample_entries = read_sample_subdirs(direct_path);
        if let Some(id) = device_id {
            if let Ok(mut list) = load_stored_devices(db) {
                if let Some(item) = list.iter_mut().find(|d| d.id == id) {
                    item.last_connected_at = Some(chrono::Utc::now().to_rfc3339());
                    let _ = persist_stored_devices(db, &list);
                }
            }
        }
        return Ok(NetworkConnectionResult {
            ok: true,
            accessible: true,
            path: target_path,
            message: "连接成功，目录可正常访问".to_string(),
            sample_entries,
        });
    }

    // 2. Linux: 若已通过 GVFS 挂载，自动映射到 /run/user/<uid>/gvfs/...
    #[cfg(target_os = "linux")]
    if !host.is_empty() && !share.is_empty() {
        if let Some(gvfs_path) = find_linux_gvfs_mount(&host, &share) {
            let sample_entries = read_sample_subdirs(Path::new(&gvfs_path));
            if let Some(id) = device_id {
                if let Ok(mut list) = load_stored_devices(db) {
                    if let Some(item) = list.iter_mut().find(|d| d.id == id) {
                        item.last_connected_at = Some(chrono::Utc::now().to_rfc3339());
                        let _ = persist_stored_devices(db, &list);
                    }
                }
            }
            return Ok(NetworkConnectionResult {
                ok: true,
                accessible: true,
                path: gvfs_path,
                message: "已定位到系统 GVFS SMB 挂载目录".to_string(),
                sample_entries,
            });
        }
        let _ = effective_password;
        return Ok(NetworkConnectionResult {
            ok: false,
            accessible: false,
            path: target_path,
            message: format!(
                "Linux 下请先在文件管理器中挂载 smb://{}/{}（或执行 gio mount / mount.cifs 挂载至 /mnt/...）后再打开",
                host, share
            ),
            sample_entries: Vec::new(),
        });
    }

    // 3. 若只是检测主机端口是否在线，给出明确提示
    let _ = effective_password;
    if !host.is_empty() {
        let port_hint = if let Ok(ip) = host.parse::<IpAddr>() {
            let online = TcpStream::connect_timeout(
                &SocketAddr::new(ip, SMB_PORT),
                Duration::from_millis(600),
            )
            .is_ok();
            if online {
                "主机 SMB 端口 (445) 在线，但共享路径不可访问，请检查共享名或填写用户名/密码"
            } else {
                "无法连接主机 SMB 端口 (445)，请检查 IP/网络或 NAS 是否开启 SMB 服务"
            }
        } else {
            "路径当前不可访问，请检查主机名、共享名或认证凭据"
        };
        return Ok(NetworkConnectionResult {
            ok: false,
            accessible: false,
            path: target_path,
            message: port_hint.to_string(),
            sample_entries: Vec::new(),
        });
    }

    Ok(NetworkConnectionResult {
        ok: false,
        accessible: false,
        path: target_path,
        message: "指定目录不存在或无权访问".to_string(),
        sample_entries: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_host_and_subnet() {
        assert_eq!(validate_host("192.168.1.10").unwrap(), "192.168.1.10");
        assert_eq!(validate_host("\\\\192.168.1.10\\photos").unwrap(), "192.168.1.10");
        assert_eq!(validate_host("smb://my-nas.local/photos").unwrap(), "my-nas.local");
        assert!(validate_host("-evil").is_err());
        assert!(validate_host("192.168.1.1;calc").is_err());

        assert_eq!(validate_subnet_prefix("192.168.1.").unwrap(), "192.168.1");
        assert!(validate_subnet_prefix("192.168").is_err());
        assert!(validate_subnet_prefix("999.168.1").is_err());
    }

    #[test]
    fn test_validate_share_and_parsers() {
        assert_eq!(validate_share("/Photos/2026/").unwrap(), "Photos/2026");
        assert!(validate_share("../etc").is_err());
        assert!(validate_share("-bad").is_err());

        let win_out = r#"
Shared resources at \\192.168.1.10

Share name  Type  Used as  Comment
-------------------------------------------------------------------------------
ADMIN$      Disk           Remote Admin
photos      Disk           RAW archive
video       Disk
The command completed successfully.
"#;
        let parsed = parse_net_view_shares(win_out, "192.168.1.10");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].name, "photos");
        assert_eq!(parsed[0].path, "\\\\192.168.1.10\\photos");

        let linux_out = r#"
	Sharename       Type      Comment
	---------       ----      -------
	photos          Disk      Main NAS
	IPC$            IPC       IPC Service
"#;
        let parsed_l = parse_smbclient_shares(linux_out, "192.168.1.10");
        assert_eq!(parsed_l.len(), 1);
        assert_eq!(parsed_l[0].name, "photos");
    }
}
