<div align="center">

# 📸 PhotoSelect Desktop

### 新一代极速摄影选片与数字资产管理平台
**Zero-Import, Millisecond RAW+JPG Darkroom & Dual-Model AI Culling Platform**

专为商业摄影师、独立摄影师、生态摄影师与影像创作者打造的高性能桌面暗房快速初筛与管理工具。

[![Version](https://img.shields.io/badge/version-v1.5.0-38BDF8?style=flat-square&logo=git)](https://github.com/chensiqi2007/photoselect/releases)
[![Tauri](https://img.shields.io/badge/Tauri-2.0-FFC131?style=flat-square&logo=tauri&logoColor=white)](https://v2.tauri.app/)
[![Vue](https://img.shields.io/badge/Vue-3.5-4FC08D?style=flat-square&logo=vuedotjs&logoColor=white)](https://vuejs.org/)
[![Rust](https://img.shields.io/badge/Rust-1.78+-DEA584?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![TypeScript](https://img.shields.io/badge/TypeScript-5.6-3178C6?style=flat-square&logo=typescript&logoColor=white)](https://www.typescriptlang.org/)
[![TailwindCSS](https://img.shields.io/badge/Tailwind-3.4-38B2AC?style=flat-square&logo=tailwind-css&logoColor=white)](https://tailwindcss.com/)
[![License: AGPL v3](https://img.shields.io/badge/License-AGPL_v3-blue.svg?style=flat-square)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows%20|%20Linux-lightgrey?style=flat-square)](#)

<br/>

<a href="https://get.microsoft.com/installer/download/9mwnhgc08xkm?referrer=appbadge" target="_blank">
	<img src="https://get.microsoft.com/images/en-us%20dark.svg" width="210" alt="Get it from Microsoft Store"/>
</a>

<br/>

[✨ v1.5.0 新特性](#-v150-核心升级) • [🏗️ 开源架构与安全设计](#️-open-core-架构与模型加密概念) • [📊 实测基准](#-ai-引擎实测基准发行版) • [🌟 核心功能](#-核心功能矩阵) • [⌨️ 快捷键](#️-全键盘暗房盲操指南) • [📷 RAW 格式](#-相机-raw-与视频格式支持) • [🚀 编译打包](#-快速上手与多平台打包) • [📜 更新日志](CHANGELOG.md)

</div>

---

## ✨ v1.5.0 核心升级

> 完整变更记录请查看 [CHANGELOG.md](CHANGELOG.md)。

- **双模型 AI 选片架构（内置极速小模型 + 可选 Pro 增强模型）**
  - 默认保留内置轻量人眼模型，零等待离线打分；支持在设置中一键下载/启用 **Pro 增强模型**与 **Ollama 本地视觉大模型（VLM）**。
  - 兼容 **4GB+ 显存**显卡：内置 `auto` / `low_4gb` / `balanced_6gb` / `high_12gb` 显存档位，预设支持 `qwen3-vl:2b`、`qwen2.5vl:3b`、`qwen3-vl:4b`、`gemma3:4b`，本地直连免 API Key，原生 JSON Schema 输出与 `<think>` 自动剥离。
- **EyeFocusPro 增强双头人眼模型 & CullingPro 多任务自动选片模型**（商业发行版内置）
  - **EyeFocusPro** 融合 `ConvNeXt-Base`（BSD-3-Clause）多尺度纹理、DoG MTF 光学衰减曲线与 `EyeMicroFocusNet v2.1` + 双视角 TTA，在独立评估集上实现 **`95.00%` Acc / `95.00%` Macro-F1 / `100.00%` 排序一致性 / `0` 严重误判**。
  - **CullingPro** 一次性输出 `128-D` 语义聚类向量、校准摄影技术质量分与 6 类真实场景分类；在 45 组困难连拍（135 张含裁剪/拖影/过欠曝）上聚类 F1 较旧版 **`+8.44%`**，`Best-Shot Top-1` **`100.00%`**。
- **YuNet + SFace 抗漂移人物聚类升级**
  - 新增 EXIF Orientation（6/8）竖拍自动校正、`2×2` 重叠滑窗远景检测、侧脸安全的 5 点几何合理性校验，以及**完全连接同图互斥聚类**，彻底避免跨人物雪球误合并。
- **VLM 确定性物理防误选校准**
  - 自动向多模态大模型注入高光溢出 `%`、暗部死黑 `%`、动态范围、高分辨率主体锐度与眼部睁闭状态；当端侧检测到闭眼或严重脱焦（`< 45`）时，自动拦截小参数模型的误判 `pick`。
- **商业级 `.psm v1` 加密模型容器**
  - 全部私有与商用分发模型均采用 **`AES-256-GCM` AEAD + `HKDF-SHA256`** 加密封装，运行时仅在 `zeroize::Zeroizing` 安全内存内瞬态解密并即时擦除（详见下方架构说明）。

---

## 🏗️ Open-Core 架构与模型加密概念

本项目采用 **Open-Core（软件开源 + 闭源商业 AI 内核与权重隔离）** 模式：

| 层次 | 开源状态 | 协议 / 说明 |
| :--- | :---: | :--- |
| **桌面框架、UI、暗房视口、RAW/视频解码、XMP 同步、批量导出** | ✅ 完全开源 | `AGPL-3.0`（本仓库完整提供） |
| **本地 VLM 融合接口、显存档位调度、物理防误选守卫、社区感知哈希回退** | ✅ 完全开源 | `AGPL-3.0`（无闭源目录时自动编译社区回退实现） |
| **私有端侧 AI 推理内核与模型训练管线** | 🔒 商业闭源 | 不包含在本公开仓库中（`src-tauri/src/proprietary/` 与 `ml_pipeline/` 已严格忽略） |
| **预训练 / 自研模型权重文件（`.psm v1` 加密容器）** | 🔒 商业分发 | 绝不提交明文 `.onnx` / `.pth` / 密钥到 Git 仓库 |

### 模型权重保护机制（概念说明）

官方预编译发行版采用 **`.psm v1`（`PSMDL001`）认证加密容器**保护分发模型与权重：

```text
[ 88B Authenticated Header (AAD): Magic | Version | Flags | ModelID | KeyID | Nonce | PT_SHA256 ]
[ N Bytes Ciphertext: AES-256-GCM(HKDF-SHA256(master_key, KeyID, "photoselect-psm-v1|" + ModelID)) ]
[ 16B GCM Authentication Tag ]
```

1. **逐模型独立密钥派生**：基于 `HKDF-SHA256` 为每个模型生成独立加密密钥，防止跨模型替换与重放。
2. **完整头部与密文鉴权**：88 字节头部整体作为 GCM AAD，任意字节篡改或错用密钥都会直接拒绝加载。
3. **无落盘瞬态内存解密**：运行时仅将密文读入内存，经 `AES-256-GCM` 校验与 `SHA-256` 复核后放入 `zeroize::Zeroizing<Vec<u8>>` 传递给 ONNX Runtime 构建会话，会话构建完毕立即清零释放。
4. **构建期密钥隔离**：公开仓库不包含任何主密钥与模型密文；商业构建通过环境变量或本地忽略密钥文件注入，并采用分片掩码 + 易失读取（`read_volatile`）防止编译器将密钥折叠为连续静态字面量。

> **关于开源编译**：任何人直接 `git clone` 本公开仓库即可正常完成前端构建与 Tauri 编译；系统会在构建期自动探测是否存在闭源目录，不存在时平滑启用开放的 `64-bit dHash` 社区回退实现。

---

## 📊 AI 引擎实测基准（发行版）

在 `datasets/eval_full_manifest.json` 端到端评估套件上（`model-tier = enhanced`，零验证集泄漏），三个计算后端均通过 **`≥ 95%`** 自动化门禁校验：

| 评测任务 | GPU (`RTX 5070 Ti`) | NPU (`Intel AI Boost`) | CPU AI (`Ultra 9 275HX`) |
| :--- | :---: | :---: | :---: |
| **Eye Focus 3-Class Acc / Macro-F1** | **`95.00% / 95.00%`** (`11.53ms`) | **`95.00% / 95.00%`** (`71.86ms`) | **`95.00% / 95.00%`** (`70.93ms`) |
| **Eye Triplet 排序 / 严重误判** | **`100.00%` / `0`** | **`100.00%` / `0`** | **`100.00%` / `0`** |
| **Face Detection Recall**（标准 / EXIF 竖拍 / 远景） | **`100.00%`** (`36/36`) | **`100.00%`** (`36/36`) | **`100.00%`** (`36/36`) |
| **Person ID Clustering F1** | **`100.00%`** (`445ms`) | **`100.00%`** (`4757ms`) | **`100.00%`** (`1953ms`) |
| **Burst Clustering / Best-Shot Top-1** | **`100.00% / 100.00%`** | **`100.00% / 100.00%`** | **`100.00% / 100.00%`** |

- **独立泛化压测**：
  - `EyeFocusPro` 在 **600 只未见多随机种子眼**（40 眼 × 3 类 × 5 新种子）上达到 **`93.33%`**（严重误判 `0`），DirectML GPU 单次稳态基准 **`5.73ms` (`172 FPS`)**。
  - `CullingPro` 在 **45 组未见困难连拍**（135 张含裁剪/旋转/拖影/过欠曝）上聚类 F1 达 **`87.94%`**（较旧版 `79.50%` 提升 `+8.44%`），`Best-Shot Top-1` **`100.00%`**，DirectML GPU 稳态基准 **`7.93ms` (`126 FPS`)**。
- **合规透明说明**：闭眼辅助头（`open_prob`）当前使用肤色匹配合成闭眼负样本训练，实际使用中仍以 MediaPipe blendshapes 为主判据；全部 6 个发行版 `.psm v1` 容器合计约 **`719 MB`**（按需外置加载 `eye_focus_pro.psm` / `culling_pro.psm`，核心安装包保持轻量）。

---

## 🌟 核心功能矩阵

- **⚡ 零导入 · 即开即看 (Zero-Import)**：直连 SD / CFexpress 存储卡或本地目录，双级 LRU 缓存与虚拟化视口，免等待建库。
- **🔗 RAW + JPG 智能绑定**：同名标准图与原厂 RAW 自动聚合为单一卡片，评级/标记/导出全程联动。
- **🎬 专业视频直读与 HTTP 206 流播**：支持 `.mp4/.mov/.m4v/.mkv/.avi/.webm/.mts/.m2ts`，8MB 分块拖拽零卡顿，0.5x–2.0x 倍速与边看边选。
- **🎨 Apple 暗房美学 & 18% 中性灰视口**：毛玻璃磨砂 HUD、WebGL 2.0 Shader 峰值对焦、100% 像素无损缩放与双图联动对比。
- **👁️ Narrative Select 风格人眼特写**：MediaPipe 468 关键点 + 端侧增强模型混合检视，点击眼部特写卡视口自动吸附居中。
- **🧩 网格分组 & 可折叠聚类组**：支持按不分组 / 人物 / 连拍·同主体 / 日期分区，组级批量留用/淘汰/留优汰次，折叠状态持久化。
- **📊 实时 RGB 直方图 & 多选撤销**：`Shift`/`Ctrl`/`Ctrl+A` 批量操作、50 步撤销重做、安全移入系统回收站、全局搜索排序、无损 90° 预览旋转与外部修图联动。
- **📦 流式导出 & Lightroom `.xmp` 双向同步**：支持仅导出 RAW / RAW+JPG / 按人物分目录 / 视频独立归类，兼容层级关键字 `<lr:hierarchicalSubject>`。
- **🔍 High-DPI 四档无损缩放**：`100% / 125% / 150% / 200%`（`Ctrl+=` / `Ctrl+-` / `Ctrl+0`）。
- **🌐 多语言与双主题**：简体中文、繁體中文、English，深色暗房 / 浅色日间一键切换。

---

## ⌨️ 全键盘暗房盲操指南

| 操作功能 | 快捷键 | 详细说明 |
| :--- | :---: | :--- |
| **星级评定** | <kbd>0</kbd> – <kbd>5</kbd> | 赋予 0–5 星评分 |
| **留用 / 淘汰 / 清除旗标** | <kbd>P</kbd> / <kbd>X</kbd> / <kbd>U</kbd> | 绿色留用 / 红色淘汰 / 清除标记 |
| **色标标记** | <kbd>6</kbd> / <kbd>7</kbd> / <kbd>8</kbd> / <kbd>9</kbd> / <kbd>0</kbd> | 红 / 黄 / 绿 / 蓝 / 清除 |
| **翻页导航** | <kbd>←</kbd> <kbd>→</kbd> 或 <kbd>A</kbd> <kbd>D</kbd> | 快速浏览相邻照片 |
| **100% 缩放 / 视频播放** | <kbd>Space</kbd> 或双击 | 照片光标锚点 100% 放大；视频播放/暂停 |
| **峰值对焦 / 人眼微窗** | <kbd>F</kbd> / <kbd>Z</kbd> | 开关 GPU 峰值轮廓 / 展开人眼特写 |
| **对比互换 / 旋转预览** | <kbd>S</kbd> / <kbd>R</kbd> | A/B 互换 / 无损 90° 预览旋转（`Shift+R` 反向） |
| **分组跳转 / 折叠组** | <kbd>[</kbd> <kbd>]</kbd> / <kbd>H</kbd> / <kbd>Shift+H</kbd> | 跨组跳转 / 折叠当前组 / 全部折叠切换 |
| **搜索 / 多选 / 撤销** | <kbd>/</kbd> 或 <kbd>Ctrl+F</kbd> / <kbd>Ctrl+A</kbd> / <kbd>Ctrl+Z</kbd> | 全局搜索 / 全选 / 撤销（`Ctrl+Shift+Z` 重做） |
| **界面缩放** | <kbd>Ctrl</kbd>+<kbd>+</kbd> / <kbd>-</kbd> / <kbd>0</kbd> | 100%–200% 四档步进与复位 |

---

## 📷 相机 RAW 与视频格式支持

| 品牌 / 类型 | 扩展名 |
| :--- | :--- |
| **Sony (索尼)** | `.ARW`, `.srf`, `.sr2` |
| **Canon (佳能)** | `.CR3`, `.CR2` |
| **Nikon (尼康)** | `.NEF`, `.NRW` |
| **Fujifilm (富士)** | `.RAF` |
| **Adobe 通用 / 徕卡 / 大疆** | `.DNG` |
| **Panasonic / OM System** | `.RW2`, `.ORF` |
| **标准位图与相机视频** | `.JPG`, `.JPEG`, `.PNG`, `.WebP`, `.MP4`, `.MOV`, `.M4V`, `.MKV`, `.AVI`, `.WebM`, `.MTS`, `.M2TS` |

---

## 🛠️ 技术栈

- **桌面运行时**：[Tauri 2.0](https://v2.tauri.app/) (Rust 1.78+)
- **前端界面**：[Vue 3.5](https://vuejs.org/) + [TypeScript 5.6](https://www.typescriptlang.org/) + [Vite 5.4](https://vitejs.dev/) + [Pinia 2.2](https://pinia.vuejs.org/) + [Tailwind CSS 3.4](https://tailwindcss.com/)
- **图形与解码**：WebGL 2.0 Fragment Shader、`rawler`、`image`、`rusqlite`、`tokio`、`rayon`
- **加密与安全**：`aws-lc-rs`（AES-256-GCM / HKDF-SHA256）、`sha2`、`zeroize`
- **端侧推理与扩展**：`@mediapipe/tasks-vision`（离线 Wasm）、ONNX Runtime（DirectML / OpenVINO NPU / CPU）、Ollama 原生本地 VLM 接口

---

## 🚀 快速上手与多平台打包

### 环境要求

- **Node.js** ≥ 18（推荐 20 / 22 LTS）
- **Rust** ≥ 1.78 (`rustup update stable`)
- **Windows**：Visual Studio C++ Build Tools (MSVC)
- **Linux**：`libwebkit2gtk-4.1-dev`、`libayatana-appindicator3-dev`、`librsvg2-dev`、`libssl-dev`、`libxdo-dev`、`rpm`

### 本地开发

```bash
git clone https://github.com/chensiqi2007/photoselect.git
cd photoselect
npm install
npm run tauri:dev
```

### 构建安装包

```bash
# 前端类型检查与生产构建
npm run build

# Windows 安装包 (.exe / NSIS / MSI)
.\build-exe.ps1       # 或 npx tauri build

# Windows Microsoft Store MSIX
npm run build:msix

# Linux 安装包 (.deb / .rpm，支持在 Linux 原生或 Windows WSL Ubuntu 中执行)
bash ./build-linux.sh # 或 npm run build:linux
```

> 推送 `v*` 标签（如 `v1.5.0`）时，GitHub Actions 工作流 [`.github/workflows/release.yml`](.github/workflows/release.yml) 也会自动并行构建 Windows 安装包及 Linux `.deb` / `.rpm` / `.AppImage`。

---

## 🗺️ 更新计划 (Roadmap)

- **v1.5.0（已完成）**：双模型 Pro 增强 AI 选片引擎（`EyeFocusPro` + `CullingPro`）、4GB+ 显存本地 VLM 融合与防误选校准、抗漂移人物聚类、`AES-256-GCM` `.psm v1` 商业加密容器、更新提示与开源安全加固。
- **v1.6.0**：人物/相似度聚类结果 SQLite 本地缓存、导出预设模板、万张级网格虚拟化（Virtual Grid）、macOS `.dmg` 原生打包。
- **v2.0.0**：真实闭眼数据集与大规模人像扩充微调、可配置评片权重模板、本地离线 HTML/PDF 审片接触表。

---

## 🤝 开源致谢与协议合规

本项目算法理念借鉴并致敬 [SuperPicky](https://github.com/jamesphotography/SuperPicky) (AGPL-3.0)、[OSEA](https://github.com/sun-jiao/osea) (GPL-3.0)、[AviList](https://doi.org/10.2173/avilist.v2025) (CC BY 4.0)、[TOPIQ](https://github.com/chaofengc/IQA-PyTorch) 及 OpenCV Zoo **[YuNet](https://github.com/opencv/opencv_zoo)** (MIT) / **[SFace](https://github.com/opencv/opencv_zoo)** (Apache-2.0)。

### 许可证 (License)

本公开仓库遵循 **[GNU Affero General Public License v3.0 (GNU AGPL-3.0)](LICENSE)** 开源。商业闭源推理内核与加密 `.psm v1` 模型权重归版权方所有，独立授权分发。
