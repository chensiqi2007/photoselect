# Changelog

All notable changes to **PhotoSelect Desktop** are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/).

> **Open-Core 说明**：本开源仓库包含完整的桌面框架、前端暗房 UI、Zero-Import 解码与导出管线、本地 VLM 融合接口及基础感知哈希回退实现。商业闭源 AI 推理内核与加密模型权重（`.psm v1`）不包含在本仓库中，由官方预编译发行版单独提供。

---

## [1.5.0] - 2026-12-29

### Added
- **双模型 AI 选片架构（内置极速小模型 + 可选增强模型）**：
  - 保留内置轻量人眼模型（`fast` 档位）实现零等待离线打分；支持在设置中按需启用 Pro 增强档位（`enhanced`）。
  - 集成 **内置托管 Ollama 本地多模态视觉大模型（VLM）** 预设管理：`qwen3-vl:2b`（4GB 显卡首选）、`qwen2.5vl:3b`、`qwen3-vl:4b`、`gemma3:4b`，自动检测显卡显存并支持 `auto` / `low_4gb` / `balanced_6gb` / `high_12gb` 显存档位；支持免 UAC 一键自动安装官方 Ollama 便携版至应用托管目录、静默后台启动（`ollama serve` 无黑窗），退出应用时仅清理自启进程（不影响用户预装的外部 Ollama）。
  - 支持免 API Key 直连本地 `127.0.0.1:11434` / `localhost` 推理服务，并通过原生 `/api/chat` + JSON Schema 强制结构化输出、自动剥离 `<think>` 标签与批量失败单图重试。
  - 新增本地 **一键派生选片专精模型（`/api/create`）** 与首次更新提示弹窗（`WhatsNewModal.vue`）。
- **增强型视觉与自动选片引擎（商业闭源发行版内置）**：
  - **EyeFocusPro 增强双头模型**：融合 `ConvNeXt-Base`（BSD-3-Clause）多尺度纹理特征、DoG MTF 光学物理特征与 `EyeMicroFocusNet v2.1` + 双视角水平翻转 TTA；在 120 眼独立评估集上达到 **`95.00%` Acc / `95.00%` Macro-F1 / `100.00%` Triplet 排序 / `0` 严重误判**（在 600 只未见多随机种子眼压测中达 `93.33%`、`0` 严重误判），单帧 GPU 稳态基准 `~5.7ms`。
  - **CullingPro 多任务自动选片模型**：基于 `ConvNeXt-Base`（`224×224`）一次性输出 `128-D` 语义聚类向量、校准技术质量分与 6 类场景标签；在 45 组未见困难连拍场景（135 张）上较旧版 `embed_v2` 聚类 F1 提升 **`+8.44%`**（`79.50% → 87.94%`），`Best-Shot Top-1` **`100.00%`**，GPU 基准 `avg 7.93ms`。
- **商业级加密模型容器（`.psm v1`）**：
  - 所有分发模型与权重均采用 **`AES-256-GCM` AEAD + `HKDF-SHA256`** 每模型独立派生密钥加密封装（`PSMDL001` 格式，含 88 字节认证头与明文 SHA-256 校验）。
  - 运行时仅在 `zeroize::Zeroizing` 受保护内存中瞬态解密并即时擦除；主密钥通过构建期 XOR 分片 + `read_volatile` 重建，杜绝二进制静态明文提取。
- **VLM 确定性物理防误选校准**：
  - 向 VLM 融合遥测注入高光溢出 `%`、暗部死黑 `%`、动态范围、高分辨率主体锐度、AI 质量分与场景标签。
  - 新增本地防误选守卫（`apply_fusion_physics_guard`）：当端侧检测到闭眼或主眼锐度 `< 45` 时，自动拦截小参数 VLM 的 `pick` 误判、封顶分数并附带中文原因。

### Changed
- **YuNet + SFace 抗漂移人物聚类升级**：
  - 改为强置信度建簇（`score >= 0.65`, `>= 32px`）+ **完全连接同图互斥聚类**（Complete-Linkage + Same-Photo Cannot-Link），默认阈值调整为 `0.50`。
  - 新增侧脸安全的 5 点几何合理性校验（`iod_ratio ∈ [0.06, 0.82]`），杜绝跨人物雪球误合并；15 人基准 `Person ID F1` 提升至 **`100.00%`**（GPU 耗时 `445ms`）。
- **版本与文档统一升级至 `v1.5.0`**：同步更新 `package.json`、`Cargo.toml`、`tauri.conf.json`、`msix-config.json`、三语文案、`WhatsNewModal.vue`、官网页及 `README.md`。
- **开源仓库安全加固**：进一步完善 `.gitignore`（补充 `*.pth` / `*.pt` / `*.safetensors`），确保公开仓库严格零模型权重、零密钥、零闭源核心泄露。

### Fixed
- 修复本地 Ollama / localhost 无 API Key 时被误拦截的问题。
- 修复 JPEG EXIF Orientation（6/8）竖拍照片在人脸检测中的方向倒置问题，并加入 `2×2` 重叠滑窗提升远景小脸召回率（36/36 `100.00%`）。
- 修复 MediaPipe 混合检出中眼部裁切丢失、闭眼/眨眼盲区与评分标签不一致问题。

---

## [1.4.1] - 2026-12

### Changed
- 同步端到端多任务评测工具 `eval_models` 接口与内部版本号。
- 优化网络与设置界面细节稳定性。

---

## [1.4.0] - 2026-12

### Added
- **网格分组显示与可折叠聚类组**：支持按不分组 / 人物 / 连拍·同主体 / 拍摄日期分区，折叠状态按目录持久化。
- **组级一键批量操作**：整组留用 / 整组淘汰 / 留优汰次（接入撤销栈）。
- **分组键盘盲操**：新增 `[` / `]` 跨组跳转、`H` / `Shift+H` 折叠切换。

### Fixed
- 修复 Tailwind CSS v3 下 `aspect-4/3` 等类名导致的网格卡片比例变形问题。

---

## [1.3.0] - 2026-11

### Added
- 实时 RGB / 亮度直方图与高光/暗部溢出提示。
- 多选批量打标 & 50 步撤销重做栈。
- 安全移入系统回收站（Windows / Linux）。
- 全局搜索、多维排序、外部修图联动与无损 90° 预览旋转。
- 首次启动 6 步交互式新手向导。
