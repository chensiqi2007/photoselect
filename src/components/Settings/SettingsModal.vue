<script setup lang="ts">
import {
  X,
  Moon,
  Sun,
  Globe,
  Monitor,
  Check,
  Eye,
  ZoomIn,
  Sliders,
  Cpu,
  Download,
  Trash2,
  RefreshCw,
  Sparkles,
  BookOpen,
} from "lucide-vue-next";
import { usePhotoStore } from "../../stores/photoStore";
import { useI18n, type Locale } from "../../i18n";
import { nextTick, onMounted, ref } from "vue";
import { open } from "@tauri-apps/plugin-dialog";
import type { ComputeBackendMode } from "../../types/photo";

const store = usePhotoStore();
const { t, locale, setLocale } = useI18n();

const backendOptions: { id: ComputeBackendMode; label: string; badge: string; desc: string }[] = [
  { id: "auto", label: "Auto 智能调度", badge: "优先 NPU", desc: "自动探测并优先调用 Intel AI Boost NPU 硬件" },
  { id: "npu", label: "Intel® NPU 驱动", badge: "W8A8 INT8", desc: "Level Zero 静态图对称 INT8 量化神经加速" },
  { id: "gpu", label: "GPU 显卡驱动", badge: "DirectML", desc: "DirectX 12 FP16 半精度张量并行管线" },
  { id: "cpu_ai", label: "CPU 神经网络", badge: "128-D 向量", desc: "Rayon 多核 INT8 语义嵌入与中心焦点锐度网" },
  { id: "cpu_classic", label: "CPU 传统哈希", badge: "64-bit dHash", desc: "免模型 9x8 灰度差分感知哈希极速模式" },
];

const handleSelectBackend = async (mode: ComputeBackendMode) => {
  await store.setComputeBackend(mode);
};
const aiEnabled = ref(false);
const aiBaseUrl = ref("https://api.openai.com/v1");
const aiModel = ref("gpt-4o-mini");
const aiApiKey = ref("");
const clearApiKey = ref(false);
const dualModelFusion = ref(true);
const vramProfile = ref("auto");
const eyeModelTier = ref<"fast" | "enhanced">("fast");
const specializingTag = ref("");
const showCloudConfig = ref(false);
const aiBusy = ref(false);
const aiMessage = ref("");
const vlmProbing = ref(false);
const vlmError = ref("");
const dualModelSectionRef = ref<HTMLElement | null>(null);

const vramProfileOptions = [
  { id: "auto", label: "Auto 自动", desc: "按显卡显存自动匹配" },
  { id: "low_4gb", label: "4GB 兼容", desc: "batch=1 · 640px · ctx=2048" },
  { id: "balanced_6gb", label: "6–8GB 均衡", desc: "batch=2 · 768px · ctx=4096" },
  { id: "high_12gb", label: "10GB+ 高清", desc: "batch=2 · 1024px · ctx=8192" },
];

const handleSelectEyeTier = async (tier: "fast" | "enhanced") => {
  vlmError.value = "";
  try {
    const res = await store.setEyeModelTier(tier);
    eyeModelTier.value = res.eyeModelTier;
    aiMessage.value =
      tier === "enhanced"
        ? res.eyeProAvailable
          ? "已启用增强双头人眼模型 (EyeFocusPro 128×128 锐度+闭眼 + 高清 Best-Shot)"
          : "已设为增强档位（未检测到 Pro 模型文件，将自动回退至内置 v2.1）"
        : "已切换为内置轻量人眼模型 (v2.1 96×96, 366 KB)";
  } catch (err) {
    vlmError.value = String(err);
  }
};

const handleSelectVramProfile = async (profile: string) => {
  vramProfile.value = profile;
  try {
    await store.saveAiSettings({
      enabled: aiEnabled.value,
      baseUrl: aiBaseUrl.value,
      model: aiModel.value,
      apiKey: "",
      clearApiKey: false,
      dualModelFusion: dualModelFusion.value,
      vramProfile: profile,
      eyeModelTier: eyeModelTier.value,
    });
  } catch (err) {
    vlmError.value = String(err);
  }
};

const handleSpecializePreset = async (presetId: string) => {
  specializingTag.value = presetId;
  vlmError.value = "";
  aiMessage.value = "";
  try {
    const specializedId = await store.createSpecializedVlm(presetId, vramProfile.value);
    await handleActivatePreset(specializedId);
    aiMessage.value = `已一键生成并启用选片专精模型 ${specializedId}（零额外磁盘占用，已固化 4GB+ 显存安全参数）`;
  } catch (err) {
    vlmError.value = String(err);
  } finally {
    specializingTag.value = "";
  }
};

const formatBytes = (bytes: number) => {
  if (!bytes || bytes <= 0) return "";
  const gb = bytes / (1024 * 1024 * 1024);
  if (gb >= 1) return `${gb.toFixed(2)} GB`;
  return `${(bytes / (1024 * 1024)).toFixed(0)} MB`;
};

const autoStartAttempted = ref(false);

const refreshLocalVlm = async (allowAutoStart = false) => {
  vlmProbing.value = true;
  vlmError.value = "";
  try {
    const status = await store.probeLocalVlm();
    if (
      allowAutoStart &&
      !autoStartAttempted.value &&
      status &&
      !status.ollamaRunning &&
      status.ollamaBinaryFound
    ) {
      autoStartAttempted.value = true;
      await handleStartOllama(true);
    }
  } catch (err) {
    vlmError.value = String(err);
  } finally {
    vlmProbing.value = false;
  }
};

const handleStartOllama = async (silent = false) => {
  vlmError.value = "";
  if (!silent) aiMessage.value = "";
  try {
    const st = await store.startOllama();
    if (st?.ollamaRunning && !silent) {
      aiMessage.value =
        st.ollamaSource === "bundled" || st.ollamaSource === "managed"
          ? "内置 Ollama 已在后台静默启动"
          : "Ollama 已在后台静默启动";
    }
  } catch (err) {
    vlmError.value = String(err);
  }
};

const handleInstallOllama = async () => {
  vlmError.value = "";
  aiMessage.value = "";
  try {
    await store.installManagedOllama();
    aiMessage.value = "内置 Ollama 已自动安装并在后台启动，现在可一键下载增强模型";
  } catch (err) {
    vlmError.value = String(err);
  }
};

const handleDownloadPreset = async (modelTag: string) => {
  vlmError.value = "";
  aiMessage.value = "";
  try {
    await store.pullEnhancedModel(modelTag);
    aiMessage.value = `增强模型 ${modelTag} 下载完成，点击「设为当前」即可启用。`;
  } catch (err) {
    vlmError.value = String(err);
  }
};

const handleActivatePreset = async (modelTag: string) => {
  aiBusy.value = true;
  vlmError.value = "";
  try {
    const endpoint = store.localVlmStatus?.endpoint || "http://127.0.0.1:11434";
    aiBaseUrl.value = `${endpoint.replace(/\/$/, "")}/v1`;
    aiModel.value = modelTag;
    aiEnabled.value = true;
    await store.saveAiSettings({
      enabled: true,
      baseUrl: aiBaseUrl.value,
      model: aiModel.value,
      apiKey: "",
      clearApiKey: false,
      dualModelFusion: dualModelFusion.value,
    });
    aiMessage.value = `已切换为双模型模式：内置小模型 + 本地 ${modelTag}`;
  } catch (err) {
    vlmError.value = String(err);
  } finally {
    aiBusy.value = false;
  }
};

const handleDeletePreset = async (modelTag: string) => {
  vlmError.value = "";
  try {
    await store.deleteEnhancedModel(modelTag);
    aiMessage.value = `已删除本地模型 ${modelTag} 并释放磁盘空间`;
  } catch (err) {
    vlmError.value = String(err);
  }
};

const handleToggleFusion = async (checked: boolean) => {
  dualModelFusion.value = checked;
  try {
    await store.saveAiSettings({
      enabled: aiEnabled.value,
      baseUrl: aiBaseUrl.value,
      model: aiModel.value,
      apiKey: "",
      clearApiKey: false,
      dualModelFusion: checked,
    });
  } catch (err) {
    vlmError.value = String(err);
  }
};

onMounted(async () => {
  try {
    if (!store.computeCapabilities) {
      await store.loadComputeCapabilities();
    }
    await store.loadExternalEditor();
    await store.loadAiSettings();
    aiEnabled.value = store.aiSettings?.enabled ?? false;
    aiBaseUrl.value = store.aiSettings?.baseUrl ?? aiBaseUrl.value;
    aiModel.value = store.aiSettings?.model ?? aiModel.value;
    dualModelFusion.value = store.aiSettings?.dualModelFusion ?? true;
    vramProfile.value = store.aiSettings?.vramProfile ?? "auto";
    eyeModelTier.value = store.aiSettings?.eyeModelTier ?? "fast";
    showCloudConfig.value = Boolean(
      store.aiSettings?.baseUrl && !store.aiSettings.isLocalEndpoint && store.aiSettings.enabled
    );
    await refreshLocalVlm(true);

    if (store.settingsScrollSection === "dual-model") {
      store.settingsScrollSection = "";
      await nextTick();
      dualModelSectionRef.value?.scrollIntoView({ behavior: "smooth", block: "start" });
    }
  } catch (error) {
    aiMessage.value = String(error);
  }
});

const saveAi = async () => {
  aiBusy.value = true;
  aiMessage.value = "";
  try {
    await store.saveAiSettings({
      enabled: aiEnabled.value,
      baseUrl: aiBaseUrl.value,
      model: aiModel.value,
      apiKey: aiApiKey.value,
      clearApiKey: clearApiKey.value,
      dualModelFusion: dualModelFusion.value,
    });
    aiApiKey.value = "";
    clearApiKey.value = false;
    aiMessage.value = store.aiSettings?.isLocalEndpoint
      ? `已保存本地配置（${aiModel.value}，免 API Key）`
      : store.aiSettings?.hasApiKey
        ? t.value.settings.aiKeySaved
        : t.value.settings.aiKeyMissing;
  } catch (error) {
    aiMessage.value = String(error);
  } finally {
    aiBusy.value = false;
  }
};

const testAi = async () => {
  aiBusy.value = true;
  aiMessage.value = "";
  try {
    if (
      aiApiKey.value ||
      aiBaseUrl.value !== store.aiSettings?.baseUrl ||
      aiModel.value !== store.aiSettings?.model ||
      aiEnabled.value !== store.aiSettings?.enabled
    ) {
      await saveAi();
    }
    aiMessage.value = await store.testAiConnection();
  } catch (error) {
    aiMessage.value = String(error);
  } finally {
    aiBusy.value = false;
  }
};

const closeModal = () => {
  store.settingsModalOpen = false;
};

const handleSelectTheme = (theme: "dark" | "light") => {
  store.setTheme(theme);
};

const handleSelectLocale = (loc: Locale) => {
  setLocale(loc);
};

const handleSelectViewportBg = (bg: string) => {
  store.setViewportBg(bg);
};

const handleBrowseExternalEditor = async () => {
  try {
    const selected = await open({
      directory: false,
      multiple: false,
      title: "选择外部修图软件可执行文件 (如 Photoshop.exe / Lightroom.exe)",
    });
    if (selected && typeof selected === "string") {
      await store.saveExternalEditor(selected);
    }
  } catch (err) {
    console.error("选择外部编辑器失败:", err);
  }
};

const handleClearExternalEditor = async () => {
  await store.saveExternalEditor(null);
};
</script>

<template>
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/70 backdrop-blur-md select-none"
    @click.self="closeModal"
  >
    <!-- 设置对话框主体 (精工暗房/明亮工作室自适应) -->
    <div
      class="w-[660px] max-w-[94vw] max-h-[90vh] flex flex-col rounded-2xl border shadow-2xl overflow-hidden transition-colors duration-150"
      :class="[
        store.theme === 'light'
          ? 'bg-white border-zinc-200 text-zinc-900 shadow-zinc-400/20'
          : 'bg-[#18181B] border-[#2A2A30] text-zinc-100 shadow-black/80'
      ]"
    >
      <!-- 模态框顶部标头 -->
      <div
        class="h-13 px-6 flex items-center justify-between border-b"
        :class="[
          store.theme === 'light'
            ? 'bg-zinc-50 border-zinc-200'
            : 'bg-[#141416] border-[#26262C]'
        ]"
      >
        <div class="flex items-center space-x-2.5">
          <div
            class="w-7 h-7 rounded-lg flex items-center justify-center border"
            :class="[
              store.theme === 'light'
                ? 'bg-zinc-200/80 border-zinc-300 text-zinc-800'
                : 'bg-zinc-800/80 border-zinc-700 text-zinc-200'
            ]"
          >
            <Sliders class="w-3.5 h-3.5" />
          </div>
          <h2 class="text-sm font-semibold tracking-wide">
            {{ t.settings.title }}
          </h2>
        </div>
        <button
          @click="closeModal"
          class="p-1.5 rounded-lg transition-colors cursor-pointer"
          :class="[
            store.theme === 'light'
              ? 'text-zinc-500 hover:text-zinc-900 hover:bg-zinc-200'
              : 'text-zinc-400 hover:text-zinc-100 hover:bg-zinc-800'
          ]"
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      <!-- 设置核心内容区 -->
      <div class="flex-1 overflow-y-auto p-6 space-y-6">
        <!-- 1. 外观色彩模式 (Dark vs Light) -->
        <div>
          <label
            class="block text-[11px] font-semibold uppercase tracking-wider mb-2.5"
            :class="store.theme === 'light' ? 'text-zinc-500' : 'text-zinc-400'"
          >
            {{ t.settings.appearance }}
          </label>
          <div class="grid grid-cols-2 gap-3">
            <!-- 黑暗模式卡片 (纯正暗房标准) -->
            <button
              @click="handleSelectTheme('dark')"
              :class="[
                'p-3.5 rounded-xl border text-left transition-all cursor-pointer relative flex flex-col justify-between h-28 select-none',
                store.theme === 'dark'
                  ? 'border-blue-500 ring-2 ring-blue-500/40 shadow-md bg-[#202024] text-white'
                  : 'border-zinc-700/60 bg-[#141416] text-zinc-400 hover:border-zinc-600',
              ]"
            >
              <div class="flex items-center justify-between">
                <div class="flex items-center space-x-2">
                  <div class="w-6 h-6 rounded-md bg-zinc-800 border border-zinc-700 flex items-center justify-center text-amber-300">
                    <Moon class="w-3.5 h-3.5" />
                  </div>
                  <span class="text-xs font-semibold text-zinc-100">{{ t.settings.themeDark }}</span>
                </div>
                <div v-if="store.theme === 'dark'" class="w-4 h-4 rounded-full bg-blue-500 flex items-center justify-center text-white">
                  <Check class="w-2.5 h-2.5 stroke-[3]" />
                </div>
              </div>
              <p class="text-[11px] leading-relaxed text-zinc-400 line-clamp-2 mt-1">
                {{ t.settings.themeDarkDesc }}
              </p>
            </button>

            <!-- 白昼模式卡片 (明亮工作室) -->
            <button
              @click="handleSelectTheme('light')"
              :class="[
                'p-3.5 rounded-xl border text-left transition-all cursor-pointer relative flex flex-col justify-between h-28 select-none',
                store.theme === 'light'
                  ? 'border-blue-500 ring-2 ring-blue-500/40 shadow-md bg-white text-zinc-900'
                  : 'border-zinc-300 bg-zinc-50 text-zinc-600 hover:border-zinc-400',
              ]"
            >
              <div class="flex items-center justify-between">
                <div class="flex items-center space-x-2">
                  <div class="w-6 h-6 rounded-md bg-amber-50 border border-amber-200 flex items-center justify-center text-amber-500">
                    <Sun class="w-3.5 h-3.5" />
                  </div>
                  <span class="text-xs font-semibold text-zinc-900">{{ t.settings.themeLight }}</span>
                </div>
                <div v-if="store.theme === 'light'" class="w-4 h-4 rounded-full bg-blue-500 flex items-center justify-center text-white">
                  <Check class="w-2.5 h-2.5 stroke-[3]" />
                </div>
              </div>
              <p class="text-[11px] leading-relaxed text-zinc-500 line-clamp-2 mt-1">
                {{ t.settings.themeLightDesc }}
              </p>
            </button>
          </div>
        </div>

        <!-- 2. 界面多语言选择 -->
        <div>
          <label
            class="block text-[11px] font-semibold uppercase tracking-wider mb-2.5 flex items-center space-x-1.5"
            :class="store.theme === 'light' ? 'text-zinc-500' : 'text-zinc-400'"
          >
            <Globe class="w-3.5 h-3.5" />
            <span>{{ t.settings.language }}</span>
          </label>
          <div class="grid grid-cols-3 gap-2">
            <button
              v-for="item in [
                { id: 'zh-CN', label: '简体中文' },
                { id: 'zh-TW', label: '繁體中文' },
                { id: 'en-US', label: 'English' }
              ]"
              :key="item.id"
              @click="handleSelectLocale(item.id as Locale)"
              :class="[
                'px-3 py-2 rounded-xl border text-center transition-all cursor-pointer font-medium text-xs flex items-center justify-center space-x-1.5',
                locale === item.id
                  ? store.theme === 'light'
                    ? 'border-zinc-800 bg-zinc-900 text-white shadow-sm font-semibold'
                    : 'border-zinc-400 bg-zinc-100 text-zinc-900 shadow-sm font-semibold'
                  : store.theme === 'light'
                  ? 'border-zinc-200 bg-zinc-50 text-zinc-600 hover:bg-zinc-100 hover:text-zinc-900'
                  : 'border-[#2E2E36] bg-[#1E1E24] text-zinc-400 hover:bg-[#282830] hover:text-zinc-100'
              ]"
            >
              <Check v-if="locale === item.id" class="w-3.5 h-3.5 stroke-[2.5]" />
              <span>{{ item.label }}</span>
            </button>
          </div>
        </div>

        <!-- 3. 页面及字体缩放 (High-DPI 缩放 100% / 125% / 150% / 200%) -->
        <div>
          <div class="flex items-center justify-between mb-2">
            <label
              class="text-[11px] font-semibold uppercase tracking-wider flex items-center space-x-1.5"
              :class="store.theme === 'light' ? 'text-zinc-500' : 'text-zinc-400'"
            >
              <ZoomIn class="w-3.5 h-3.5" />
              <span>{{ t.settings.uiScale }}</span>
            </label>
            <span class="text-[11px] font-mono text-zinc-400">
              Ctrl + = / - / 0
            </span>
          </div>
          <div class="grid grid-cols-4 gap-2">
            <button
              v-for="scale in [100, 125, 150, 200]"
              :key="scale"
              @click="store.setUiScale(scale)"
              :class="[
                'px-2.5 py-2 rounded-xl border text-center transition-all cursor-pointer text-xs flex flex-col items-center justify-center space-y-0.5 select-none',
                store.uiScale === scale
                  ? store.theme === 'light'
                    ? 'border-zinc-800 bg-zinc-900 text-white shadow-sm font-bold'
                    : 'border-zinc-300 bg-zinc-100 text-zinc-900 shadow-sm font-bold'
                  : store.theme === 'light'
                  ? 'border-zinc-200 bg-zinc-50 text-zinc-600 hover:bg-zinc-100 hover:text-zinc-900'
                  : 'border-[#2E2E36] bg-[#1E1E24] text-zinc-400 hover:bg-[#282830] hover:text-zinc-100'
              ]"
            >
              <div class="flex items-center space-x-1">
                <Check v-if="store.uiScale === scale" class="w-3 h-3 stroke-[2.5]" />
                <span class="text-xs font-semibold">{{ scale }}%</span>
              </div>
              <span class="text-[10px] opacity-75 font-mono">
                {{ scale === 100 ? '1.0x' : scale === 125 ? '1.25x' : scale === 150 ? '1.5x' : '2.0x' }}
              </span>
            </button>
          </div>
          <p
            class="text-[11px] mt-1.5 leading-relaxed"
            :class="store.theme === 'light' ? 'text-zinc-500' : 'text-zinc-400'"
          >
            {{ t.settings.uiScaleDesc }}
          </p>
        </div>

        <!-- 4. 单图视口背景基准色 -->
        <div>
          <label
            class="block text-[11px] font-semibold uppercase tracking-wider mb-2.5 flex items-center space-x-1.5"
            :class="store.theme === 'light' ? 'text-zinc-500' : 'text-zinc-400'"
          >
            <Monitor class="w-3.5 h-3.5" />
            <span>{{ t.settings.viewportBg }}</span>
          </label>
          <div class="grid grid-cols-3 gap-2">
            <!-- 标准摄影中性灰 (暗房18%中性灰) -->
            <button
              @click="handleSelectViewportBg(store.theme === 'light' ? '#E5E5EA' : '#1E1E1E')"
              :class="[
                'flex items-center space-x-2 px-3 py-2 rounded-xl border transition-all cursor-pointer text-xs',
                (store.viewportBg === '#1E1E1E' || store.viewportBg === '#E5E5EA')
                  ? store.theme === 'light'
                    ? 'border-zinc-800 bg-zinc-900 text-white shadow-sm font-semibold'
                    : 'border-zinc-300 bg-zinc-100 text-zinc-900 shadow-sm font-semibold'
                  : store.theme === 'light'
                  ? 'border-zinc-200 bg-zinc-50 text-zinc-700 hover:bg-zinc-100'
                  : 'border-[#2E2E36] bg-[#1E1E24] text-zinc-300 hover:bg-[#282830]'
              ]"
            >
              <span
                class="w-3.5 h-3.5 rounded-full border shadow-sm flex-shrink-0"
                :style="{
                  backgroundColor: store.theme === 'light' ? '#E5E5EA' : '#1E1E1E',
                  borderColor: store.theme === 'light' ? '#AEAEB2' : '#555555'
                }"
              ></span>
              <span class="truncate">{{ t.settings.bgNeutral }}</span>
            </button>

            <!-- 纯黑底色 -->
            <button
              @click="handleSelectViewportBg('#000000')"
              :class="[
                'flex items-center space-x-2 px-3 py-2 rounded-xl border transition-all cursor-pointer text-xs',
                store.viewportBg === '#000000'
                  ? store.theme === 'light'
                    ? 'border-zinc-800 bg-zinc-900 text-white shadow-sm font-semibold'
                    : 'border-zinc-300 bg-zinc-100 text-zinc-900 shadow-sm font-semibold'
                  : store.theme === 'light'
                  ? 'border-zinc-200 bg-zinc-50 text-zinc-700 hover:bg-zinc-100'
                  : 'border-[#2E2E36] bg-[#1E1E24] text-zinc-300 hover:bg-[#282830]'
              ]"
            >
              <span class="w-3.5 h-3.5 rounded-full bg-black border border-zinc-600 shadow-sm flex-shrink-0"></span>
              <span class="truncate">{{ t.settings.bgBlack }}</span>
            </button>

            <!-- 纯白底色 -->
            <button
              @click="handleSelectViewportBg('#FFFFFF')"
              :class="[
                'flex items-center space-x-2 px-3 py-2 rounded-xl border transition-all cursor-pointer text-xs',
                store.viewportBg === '#FFFFFF'
                  ? store.theme === 'light'
                    ? 'border-zinc-800 bg-zinc-900 text-white shadow-sm font-semibold'
                    : 'border-zinc-300 bg-zinc-100 text-zinc-900 shadow-sm font-semibold'
                  : store.theme === 'light'
                  ? 'border-zinc-200 bg-zinc-50 text-zinc-700 hover:bg-zinc-100'
                  : 'border-[#2E2E36] bg-[#1E1E24] text-zinc-300 hover:bg-[#282830]'
              ]"
            >
              <span class="w-3.5 h-3.5 rounded-full bg-white border border-zinc-300 shadow-sm flex-shrink-0"></span>
              <span class="truncate">{{ t.settings.bgWhite }}</span>
            </button>
          </div>
        </div>

        <!-- 5. 智能对焦与识别检测 -->
        <div
          class="pt-4 border-t flex items-center justify-between"
          :class="store.theme === 'light' ? 'border-zinc-200' : 'border-zinc-800'"
        >
          <div class="flex items-center space-x-2.5">
            <div
              class="w-7 h-7 rounded-lg flex items-center justify-center border"
              :class="[
                store.theme === 'light'
                  ? 'bg-zinc-100 border-zinc-200 text-zinc-700'
                  : 'bg-zinc-800 border-zinc-700 text-zinc-300'
              ]"
            >
              <Eye class="w-3.5 h-3.5" />
            </div>
            <div>
              <span
                class="text-xs font-semibold block"
                :class="store.theme === 'light' ? 'text-zinc-900' : 'text-zinc-100'"
              >
                {{ t.eyeAf.settingsEyeAf }}
              </span>
              <p
                class="text-[11px] leading-tight mt-0.5"
                :class="store.theme === 'light' ? 'text-zinc-500' : 'text-zinc-400'"
              >
                {{ t.eyeAf.settingsEyeAfDesc }}
              </p>
            </div>
          </div>
          <!-- 切换开关 -->
          <button
            @click="store.toggleEyeAf"
            :class="[
              'w-10 h-5.5 rounded-full transition-colors relative cursor-pointer flex items-center px-0.5',
              store.eyeAfEnabled ? 'bg-sky-600' : store.theme === 'light' ? 'bg-zinc-300' : 'bg-zinc-700',
            ]"
          >
            <div
              :class="[
                'w-4.5 h-4.5 rounded-full bg-white shadow-sm transition-transform',
                store.eyeAfEnabled ? 'translate-x-4.5' : 'translate-x-0',
              ]"
            />
          </button>
        </div>

        <!-- 5.5 聚合识别算力驱动 (NPU / GPU / CPU Compute Driver) -->
        <section
          class="pt-4 border-t space-y-3"
          :class="store.theme === 'light' ? 'border-zinc-200' : 'border-zinc-800'"
        >
          <div class="flex items-center justify-between">
            <div class="flex items-center space-x-2">
              <div
                class="w-7 h-7 rounded-lg flex items-center justify-center border"
                :class="[
                  store.theme === 'light'
                    ? 'bg-emerald-50 border-emerald-200 text-emerald-600'
                    : 'bg-emerald-500/10 border-emerald-500/30 text-emerald-400'
                ]"
              >
                <Cpu class="w-3.5 h-3.5" />
              </div>
              <div>
                <h3
                  class="text-xs font-semibold"
                  :class="store.theme === 'light' ? 'text-zinc-900' : 'text-zinc-100'"
                >
                  聚合识别与选优算力驱动
                </h3>
                <p
                  class="text-[11px] leading-tight mt-0.5"
                  :class="store.theme === 'light' ? 'text-zinc-500' : 'text-zinc-400'"
                >
                  当前硬件: <span class="font-mono font-semibold">{{ store.computeCapabilities?.activeDeviceName || '正在探测硬件...' }}</span>
                </p>
              </div>
            </div>
            <span
              class="px-2 py-0.5 rounded-full text-[10px] font-mono border"
              :class="
                store.computeCapabilities?.npuAvailable
                  ? store.theme === 'light'
                    ? 'bg-emerald-50 text-emerald-700 border-emerald-200'
                    : 'bg-emerald-500/15 text-emerald-300 border-emerald-500/35'
                  : store.theme === 'light'
                    ? 'bg-sky-50 text-sky-700 border-sky-200'
                    : 'bg-sky-500/15 text-sky-300 border-sky-500/35'
              "
            >
              {{ store.computeCapabilities?.npuAvailable ? '⚡ NPU 已就绪' : '多核加速就绪' }}
            </span>
          </div>

          <div class="grid grid-cols-1 gap-1.5">
            <button
              v-for="opt in backendOptions"
              :key="opt.id"
              @click="handleSelectBackend(opt.id)"
              :title="opt.desc"
              :class="[
                'w-full flex items-center justify-between px-3 py-2 rounded-xl border text-left transition-all cursor-pointer text-xs',
                store.selectedComputeBackend === opt.id
                  ? store.theme === 'light'
                    ? 'bg-emerald-50 border-emerald-500 text-emerald-950 font-semibold shadow-xs'
                    : 'bg-emerald-500/15 border-emerald-500/50 text-white font-semibold shadow-xs'
                  : store.theme === 'light'
                    ? 'bg-zinc-50 border-zinc-200 text-zinc-700 hover:bg-zinc-100'
                    : 'bg-[#141418] border-[#26262E] text-zinc-300 hover:bg-[#1E1E26] hover:text-white',
              ]"
            >
              <div class="flex items-center space-x-2 min-w-0">
                <span
                  class="w-2 h-2 rounded-full shrink-0"
                  :class="
                    store.selectedComputeBackend === opt.id
                      ? 'bg-emerald-500'
                      : store.theme === 'light'
                        ? 'bg-zinc-300'
                        : 'bg-zinc-700'
                  "
                ></span>
                <div class="min-w-0">
                  <div class="truncate">{{ opt.label }}</div>
                  <div
                    class="text-[10px] truncate"
                    :class="store.theme === 'light' ? 'text-zinc-500 font-normal' : 'text-zinc-400 font-normal'"
                  >
                    {{ opt.desc }}
                  </div>
                </div>
              </div>
              <span
                class="text-[10px] font-mono px-2 py-0.5 rounded border shrink-0 ml-2"
                :class="
                  store.selectedComputeBackend === opt.id
                    ? store.theme === 'light'
                      ? 'bg-emerald-100 border-emerald-300 text-emerald-800'
                      : 'bg-emerald-500/20 border-emerald-400/40 text-emerald-300'
                    : store.theme === 'light'
                      ? 'bg-white border-zinc-200 text-zinc-500'
                      : 'bg-[#1C1C22] border-[#2C2C34] text-zinc-400'
                "
              >
                {{ opt.badge }}
              </span>
            </button>
          </div>

          <label
            class="flex items-center justify-between pt-1 text-xs cursor-pointer select-none"
            :class="store.theme === 'light' ? 'text-zinc-700' : 'text-zinc-300'"
          >
            <span>同主体聚类时自动识别场景并写入标签</span>
            <input
              type="checkbox"
              :checked="store.autoTagScene"
              @change="store.setAutoTagScene(($event.target as HTMLInputElement).checked)"
              class="h-4 w-4 accent-emerald-500 rounded cursor-pointer"
            />
          </label>
        </section>

        <!-- 6. 双模型 AI 选片引擎（保留内置轻量小模型 + 按需下载 Qwen / Gemma 增强模型） -->
        <section
          ref="dualModelSectionRef"
          class="pt-4 border-t space-y-3"
          :class="store.theme === 'light' ? 'border-zinc-200' : 'border-zinc-800'"
        >
          <div class="flex items-center justify-between gap-2">
            <div>
              <h3
                class="text-xs font-semibold flex items-center space-x-1.5"
                :class="store.theme === 'light' ? 'text-zinc-900' : 'text-zinc-100'"
              >
                <Sparkles class="w-3.5 h-3.5 text-purple-400" />
                <span>双模型 AI 选片引擎</span>
              </h3>
              <p
                class="text-[11px] mt-0.5"
                :class="store.theme === 'light' ? 'text-zinc-500' : 'text-zinc-400'"
              >
                默认保留内置轻量模型离线工作，您可按需下载增强大模型做构图/表情融合选片
              </p>
            </div>
            <button
              @click="refreshLocalVlm(false)"
              :disabled="vlmProbing"
              class="flex items-center space-x-1 px-2.5 py-1 rounded-lg border text-[11px] cursor-pointer transition-colors disabled:opacity-50"
              :class="
                store.theme === 'light'
                  ? 'border-zinc-300 hover:bg-zinc-100 text-zinc-700'
                  : 'border-[#32323A] hover:bg-[#25252D] text-zinc-300'
              "
            >
              <RefreshCw class="w-3 h-3" :class="vlmProbing ? 'animate-spin' : ''" />
              <span>刷新</span>
            </button>
          </div>

          <!-- 内置轻量小模型 + 增强高精度 ONNX 档位切换 -->
          <div class="grid grid-cols-2 gap-2">
            <button
              @click="handleSelectEyeTier('fast')"
              class="p-2.5 rounded-xl border text-left transition-all cursor-pointer"
              :class="
                eyeModelTier === 'fast'
                  ? store.theme === 'light'
                    ? 'bg-emerald-50 border-emerald-500 text-emerald-950'
                    : 'bg-emerald-500/15 border-emerald-500/50 text-white'
                  : store.theme === 'light'
                    ? 'bg-white border-zinc-200 text-zinc-700 hover:bg-zinc-50'
                    : 'bg-[#141418] border-[#26262E] text-zinc-300 hover:bg-[#1C1C22]'
              "
            >
              <div class="flex items-center justify-between">
                <span class="text-[11px] font-semibold">轻量极速 v2.1</span>
                <span class="text-[9.5px] font-mono px-1.5 py-0.2 rounded bg-emerald-500/20 text-emerald-400">
                  366KB
                </span>
              </div>
              <p class="text-[10px] mt-1 leading-snug text-zinc-400">
                96×96 常驻内置 · 0.4ms GPU / 1.4ms CPU · 任意硬件可用
              </p>
            </button>

            <button
              @click="handleSelectEyeTier('enhanced')"
              class="p-2.5 rounded-xl border text-left transition-all cursor-pointer"
              :class="
                eyeModelTier === 'enhanced'
                  ? store.theme === 'light'
                    ? 'bg-sky-50 border-sky-500 text-sky-950'
                    : 'bg-sky-500/15 border-sky-500/50 text-white'
                  : store.theme === 'light'
                    ? 'bg-white border-zinc-200 text-zinc-700 hover:bg-zinc-50'
                    : 'bg-[#141418] border-[#26262E] text-zinc-300 hover:bg-[#1C1C22]'
              "
            >
              <div class="flex items-center justify-between">
                <span class="text-[11px] font-semibold">增强双头 Pro</span>
                <span
                  class="text-[9.5px] font-mono px-1.5 py-0.2 rounded"
                  :class="
                    store.aiSettings?.eyeProAvailable
                      ? 'bg-sky-500/20 text-sky-300'
                      : 'bg-amber-500/20 text-amber-300'
                  "
                >
                  {{ store.aiSettings?.eyeProAvailable ? "已就绪" : "自动回退" }}
                </span>
              </div>
              <p class="text-[10px] mt-1 leading-snug text-zinc-400">
                128×128 锐度+睁闭眼双头 + 高清 Best-Shot 选优（&lt;40MB 显存）
              </p>
            </button>
          </div>

          <!-- 显存自适应档位 (最低支持 4GB+ 显卡) -->
          <div
            class="rounded-xl border p-2.5 space-y-2"
            :class="
              store.theme === 'light'
                ? 'bg-zinc-50 border-zinc-200'
                : 'bg-[#141418] border-[#26262E]'
            "
          >
            <div class="flex items-center justify-between text-[11px]">
              <span class="font-medium">本地大模型显存档位（支持最低 4GB+ 显卡）</span>
              <span class="font-mono text-[10px] text-zinc-400">
                {{
                  store.aiSettings?.detectedVramMb
                    ? `检测到 ${(store.aiSettings.detectedVramMb / 1024).toFixed(1)} GB VRAM`
                    : "通用/核显/4G 安全档"
                }}
              </span>
            </div>
            <div class="grid grid-cols-4 gap-1.5">
              <button
                v-for="vp in vramProfileOptions"
                :key="vp.id"
                @click="handleSelectVramProfile(vp.id)"
                :title="vp.desc"
                class="px-2 py-1.5 rounded-lg border text-center transition-all cursor-pointer"
                :class="
                  vramProfile === vp.id
                    ? store.theme === 'light'
                      ? 'bg-purple-100 border-purple-500 text-purple-950 font-semibold'
                      : 'bg-purple-500/20 border-purple-500/60 text-white font-semibold'
                    : store.theme === 'light'
                      ? 'bg-white border-zinc-200 text-zinc-600 hover:bg-zinc-100'
                      : 'bg-[#1A1A20] border-[#2A2A32] text-zinc-400 hover:text-zinc-200'
                "
              >
                <div class="text-[10.5px]">{{ vp.label }}</div>
                <div class="text-[8.5px] font-mono opacity-75 truncate">{{ vp.desc.split(' · ')[0] }}</div>
              </button>
            </div>
          </div>

          <!-- 可选本地增强模型列表 (Ollama) -->
          <div
            class="rounded-xl border p-3 space-y-2.5"
            :class="
              store.theme === 'light'
                ? 'bg-zinc-50 border-zinc-200'
                : 'bg-[#141418] border-[#26262E]'
            "
          >
            <div class="flex items-center justify-between gap-2 text-[11px]">
              <span class="font-medium">可选增强视觉大模型（内置托管 Ollama）</span>
              <div class="flex items-center gap-1.5 shrink-0">
                <span
                  class="px-2 py-0.5 rounded-full font-mono text-[10px]"
                  :class="
                    store.localVlmStatus?.ollamaRunning
                      ? 'bg-emerald-500/15 text-emerald-400'
                      : store.ollamaStarting || store.ollamaInstalling
                        ? 'bg-sky-500/15 text-sky-400'
                        : store.localVlmStatus?.ollamaBinaryFound
                          ? 'bg-amber-500/15 text-amber-400'
                          : 'bg-sky-500/15 text-sky-400'
                  "
                >
                  {{
                    store.localVlmStatus?.ollamaRunning
                      ? store.localVlmStatus.ollamaSource === "bundled" ||
                        store.localVlmStatus.ollamaSource === "managed"
                        ? "内置 Ollama 运行中"
                        : "Ollama 已连接"
                      : store.ollamaInstalling
                        ? "正在自动安装..."
                        : store.ollamaStarting
                          ? "正在后台启动..."
                          : store.localVlmStatus?.ollamaBinaryFound
                            ? "待后台启动"
                            : "未安装内置引擎"
                  }}
                </span>
                <button
                  v-if="
                    store.localVlmStatus &&
                    !store.localVlmStatus.ollamaRunning &&
                    store.localVlmStatus.ollamaBinaryFound &&
                    !store.ollamaStarting
                  "
                  @click="handleStartOllama(false)"
                  class="px-2 py-0.5 rounded-full bg-amber-500/20 hover:bg-amber-500/30 border border-amber-500/30 text-amber-300 text-[10px] font-medium transition-colors cursor-pointer"
                >
                  后台启动
                </button>
                <button
                  v-else-if="
                    store.localVlmStatus &&
                    !store.localVlmStatus.ollamaRunning &&
                    !store.localVlmStatus.ollamaBinaryFound &&
                    !store.ollamaInstalling
                  "
                  @click="handleInstallOllama"
                  class="px-2 py-0.5 rounded-full bg-[#0A84FF] hover:bg-[#0077ED] text-white text-[10px] font-medium transition-colors cursor-pointer"
                >
                  自动安装并启动
                </button>
              </div>
            </div>

            <!-- 内置 Ollama 自动安装进度条 -->
            <div
              v-if="store.ollamaInstalling && store.ollamaInstallProgress"
              class="rounded-lg border border-sky-500/30 bg-sky-500/10 p-2.5 space-y-1.5"
            >
              <div class="flex justify-between gap-2 text-[10.5px] font-mono text-sky-300">
                <span class="truncate">{{ store.ollamaInstallProgress.status }}</span>
                <span v-if="store.ollamaInstallProgress.total > 0" class="shrink-0">
                  {{ store.ollamaInstallProgress.percent.toFixed(1) }}%
                </span>
              </div>
              <div class="h-1.5 rounded-full bg-black/30 overflow-hidden">
                <div
                  class="h-full bg-sky-400 transition-all duration-150"
                  :style="{
                    width:
                      store.ollamaInstallProgress.total > 0
                        ? `${store.ollamaInstallProgress.percent}%`
                        : '35%',
                  }"
                ></div>
              </div>
            </div>

            <div class="space-y-2">
              <div
                v-for="preset in store.localVlmStatus?.presets || []"
                :key="preset.id"
                class="p-2.5 rounded-lg border flex items-center justify-between gap-2"
                :class="
                  aiEnabled && aiModel === preset.id
                    ? store.theme === 'light'
                      ? 'bg-purple-50 border-purple-400'
                      : 'bg-purple-500/15 border-purple-500/50'
                    : store.theme === 'light'
                      ? 'bg-white border-zinc-200'
                      : 'bg-[#1A1A20] border-[#2A2A32]'
                "
              >
                <div class="min-w-0 flex-1">
                  <div class="flex items-center flex-wrap gap-1.5">
                    <span class="text-xs font-semibold">{{ preset.name }}</span>
                    <span
                      v-if="preset.recommended"
                      class="text-[9.5px] px-1.5 py-0.2 rounded bg-purple-500/20 text-purple-300 font-medium"
                    >
                      推荐
                    </span>
                    <span class="text-[10px] font-mono text-zinc-400">{{ preset.sizeLabel }}</span>
                    <span
                      class="text-[9.5px] font-mono px-1.5 py-0.2 rounded"
                      :class="
                        preset.minVramGb <= 4
                          ? 'bg-emerald-500/15 text-emerald-400'
                          : 'bg-amber-500/15 text-amber-300'
                      "
                    >
                      {{ preset.minVramGb }}G+ 显存
                    </span>
                    <span class="text-[9.5px] font-mono px-1.5 py-0.2 rounded bg-white/[0.06] text-zinc-400">
                      {{ preset.license }}
                    </span>
                  </div>
                  <p
                    class="text-[10.5px] mt-0.5 leading-snug"
                    :class="store.theme === 'light' ? 'text-zinc-500' : 'text-zinc-400'"
                  >
                    {{ preset.description }}
                  </p>

                  <!-- 实时下载进度条 -->
                  <div
                    v-if="store.enhancedModelDownloading === preset.id && store.enhancedModelProgress"
                    class="mt-2 space-y-1"
                  >
                    <div class="flex justify-between text-[10px] font-mono text-purple-300">
                      <span class="truncate">{{ store.enhancedModelProgress.status }}</span>
                      <span>{{ store.enhancedModelProgress.percent.toFixed(1) }}%</span>
                    </div>
                    <div class="h-1.5 rounded-full bg-black/30 overflow-hidden">
                      <div
                        class="h-full bg-purple-500 transition-all duration-150"
                        :style="{ width: `${store.enhancedModelProgress.percent}%` }"
                      ></div>
                    </div>
                  </div>
                </div>

                <div class="flex items-center space-x-1.5 shrink-0">
                  <template v-if="preset.installed">
                    <button
                      @click="handleSpecializePreset(preset.id)"
                      :disabled="aiBusy || specializingTag === preset.id"
                      class="px-2 py-1 rounded-lg bg-sky-500/15 hover:bg-sky-500/25 border border-sky-500/30 text-sky-300 text-[10.5px] font-medium transition-colors cursor-pointer"
                      :title="`派生摄影选片专精模型 ${preset.specializedId}（零额外磁盘占用）`"
                    >
                      {{
                        specializingTag === preset.id
                          ? "定制中"
                          : preset.specializedInstalled
                            ? "已特化"
                            : "特化"
                      }}
                    </button>
                    <button
                      @click="handleActivatePreset(preset.specializedInstalled ? preset.specializedId : preset.id)"
                      :disabled="aiBusy"
                      class="px-2.5 py-1 rounded-lg text-[11px] font-medium transition-colors cursor-pointer"
                      :class="
                        aiEnabled && (aiModel === preset.id || aiModel === preset.specializedId)
                          ? 'bg-purple-600 text-white'
                          : 'bg-purple-500/20 hover:bg-purple-500/30 text-purple-300'
                      "
                    >
                      {{
                        aiEnabled && (aiModel === preset.id || aiModel === preset.specializedId)
                          ? "当前使用"
                          : "设为增强"
                      }}
                    </button>
                    <button
                      @click="handleDeletePreset(preset.id)"
                      class="p-1.5 rounded-lg text-zinc-400 hover:text-rose-400 hover:bg-rose-500/10 transition-colors cursor-pointer"
                      :title="`删除 ${preset.name} (${formatBytes(preset.installedSizeBytes)})`"
                    >
                      <Trash2 class="w-3.5 h-3.5" />
                    </button>
                  </template>
                  <button
                    v-else
                    @click="handleDownloadPreset(preset.id)"
                    :disabled="
                      (!store.localVlmStatus?.ollamaRunning && !store.localVlmStatus?.ollamaBinaryFound) ||
                      !!store.enhancedModelDownloading ||
                      store.ollamaInstalling
                    "
                    class="flex items-center space-x-1 px-2.5 py-1 rounded-lg bg-[#0A84FF] hover:bg-[#0077ED] disabled:opacity-40 text-white text-[11px] font-medium transition-colors cursor-pointer"
                  >
                    <Download class="w-3 h-3" />
                    <span>{{ store.enhancedModelDownloading === preset.id ? "下载中" : "下载" }}</span>
                  </button>
                </div>
              </div>
            </div>

            <p
              v-if="store.localVlmStatus && !store.localVlmStatus.ollamaRunning && store.localVlmStatus.ollamaBinaryFound"
              class="text-[10.5px] leading-relaxed"
              :class="store.theme === 'light' ? 'text-zinc-500' : 'text-zinc-400'"
            >
              已检测到本地 Ollama 引擎：点击「后台启动」或直接点击任意模型「下载」即可静默拉起后台服务（应用退出时仅关闭自启进程，不影响您手动运行的 Ollama）。
            </p>
            <p
              v-else-if="store.localVlmStatus && !store.localVlmStatus.ollamaRunning && !store.localVlmStatus.ollamaBinaryFound"
              class="text-[10.5px] leading-relaxed"
              :class="store.theme === 'light' ? 'text-zinc-500' : 'text-zinc-400'"
            >
              因 GPU/CUDA 推理运行库约 2.7 GB，安装包已保持精简。点击「自动安装并启动」将免管理员权限自动部署至 <span class="font-mono break-all">{{ store.localVlmStatus.ollamaManagedDir }}</span> 并后台运行。不安装完全不影响内置小模型离线使用。
            </p>
            <p v-if="vlmError" class="text-[11px] text-rose-400 break-words">{{ vlmError }}</p>
          </div>

          <!-- 双模型融合开关 -->
          <label
            class="flex items-center justify-between text-xs cursor-pointer select-none"
            :class="store.theme === 'light' ? 'text-zinc-700' : 'text-zinc-300'"
          >
            <span>启用双模型融合（ONNX 物理锐度 + 大模型构图/表情）</span>
            <input
              type="checkbox"
              :checked="dualModelFusion"
              @change="handleToggleFusion(($event.target as HTMLInputElement).checked)"
              class="h-4 w-4 accent-purple-500 cursor-pointer"
            />
          </label>

          <!-- 高级 / 云端 OpenAI 兼容配置（可折叠） -->
          <button
            @click="showCloudConfig = !showCloudConfig"
            class="text-[11px] font-medium text-sky-400 hover:text-sky-300 cursor-pointer"
          >
            {{ showCloudConfig ? "收起自定义 / 云端 API 配置" : "展开自定义 / 云端 OpenAI 兼容 API 配置" }}
          </button>

          <div v-if="showCloudConfig" class="space-y-2.5 pt-1">
            <label
              class="flex items-center justify-between text-xs"
              :class="store.theme === 'light' ? 'text-zinc-700' : 'text-zinc-300'"
            >
              <span>{{ t.settings.aiEnabled }}</span>
              <input v-model="aiEnabled" type="checkbox" class="h-4 w-4 accent-sky-600" />
            </label>
            <label
              class="block text-[11px]"
              :class="store.theme === 'light' ? 'text-zinc-600' : 'text-zinc-400'"
            >
              {{ t.settings.aiBaseUrl }}
              <input
                v-model="aiBaseUrl"
                type="url"
                autocomplete="url"
                class="mt-1 w-full px-2.5 py-1.5 rounded-lg border text-xs outline-none transition-colors"
                :class="[
                  store.theme === 'light'
                    ? 'bg-zinc-50 border-zinc-300 text-zinc-900 focus:border-sky-600'
                    : 'bg-[#141418] border-[#2E2E36] text-zinc-100 focus:border-sky-500'
                ]"
                placeholder="http://127.0.0.1:11434/v1 或 https://api.openai.com/v1"
              />
            </label>
            <label
              class="block text-[11px]"
              :class="store.theme === 'light' ? 'text-zinc-600' : 'text-zinc-400'"
            >
              {{ t.settings.aiModel }}
              <input
                v-model="aiModel"
                type="text"
                autocomplete="off"
                class="mt-1 w-full px-2.5 py-1.5 rounded-lg border text-xs outline-none transition-colors"
                :class="[
                  store.theme === 'light'
                    ? 'bg-zinc-50 border-zinc-300 text-zinc-900 focus:border-sky-600'
                    : 'bg-[#141418] border-[#2E2E36] text-zinc-100 focus:border-sky-500'
                ]"
                placeholder="qwen2.5vl:3b 或 gpt-4o-mini"
              />
            </label>
            <label
              class="block text-[11px]"
              :class="store.theme === 'light' ? 'text-zinc-600' : 'text-zinc-400'"
            >
              {{ t.settings.aiApiKey }}（本地 Ollama 可留空）
              <input
                v-model="aiApiKey"
                type="password"
                autocomplete="new-password"
                class="mt-1 w-full px-2.5 py-1.5 rounded-lg border text-xs outline-none transition-colors"
                :class="[
                  store.theme === 'light'
                    ? 'bg-zinc-50 border-zinc-300 text-zinc-900 focus:border-sky-600'
                    : 'bg-[#141418] border-[#2E2E36] text-zinc-100 focus:border-sky-500'
                ]"
              />
            </label>
            <div
              class="flex items-center justify-between gap-2 text-[11px]"
              :class="store.theme === 'light' ? 'text-zinc-500' : 'text-zinc-400'"
            >
              <span>{{ store.aiSettings?.hasApiKey ? t.settings.aiKeySaved : t.settings.aiKeyMissing }}</span>
              <label v-if="store.aiSettings?.hasApiKey" class="flex items-center gap-1.5 cursor-pointer">
                <input v-model="clearApiKey" type="checkbox" class="accent-rose-500" />
                <span>{{ t.settings.aiClearKey }}</span>
              </label>
            </div>
            <div class="flex gap-2 pt-1">
              <button
                @click="saveAi"
                :disabled="aiBusy"
                class="px-3.5 py-1.5 rounded-lg bg-sky-600 hover:bg-sky-500 disabled:opacity-50 text-xs font-medium text-white transition-colors cursor-pointer"
              >
                {{ t.settings.aiSave }}
              </button>
              <button
                @click="testAi"
                :disabled="aiBusy"
                class="px-3.5 py-1.5 rounded-lg border disabled:opacity-50 text-xs font-medium transition-colors cursor-pointer"
                :class="[
                  store.theme === 'light'
                    ? 'border-zinc-300 hover:bg-zinc-100 text-zinc-700'
                    : 'border-[#32323A] hover:bg-[#25252D] text-zinc-300'
                ]"
              >
                {{ t.settings.aiTest }}
              </button>
            </div>
          </div>
          <p v-if="aiMessage" class="text-[11px] text-emerald-400 break-words">{{ aiMessage }}</p>
        </section>

        <!-- 6.5 外部修图软件联动 -->
        <div
          class="pt-4 border-t space-y-2"
          :class="store.theme === 'light' ? 'border-zinc-200' : 'border-zinc-800'"
        >
          <div class="flex items-center justify-between text-xs">
            <span class="font-semibold" :class="store.theme === 'light' ? 'text-zinc-900' : 'text-zinc-100'">
              外部修图软件路径
            </span>
            <div class="flex items-center space-x-2">
              <button
                @click="handleBrowseExternalEditor"
                class="px-2.5 py-1 rounded-lg bg-[#0A84FF]/20 hover:bg-[#0A84FF]/30 text-[#64D2FF] text-[11px] font-medium cursor-pointer"
              >
                选择程序
              </button>
              <button
                v-if="store.externalEditorPath"
                @click="handleClearExternalEditor"
                class="px-2 py-1 rounded-lg bg-white/[0.06] hover:bg-white/[0.12] text-[#8E8E93] text-[11px] cursor-pointer"
              >
                恢复默认
              </button>
            </div>
          </div>
          <p class="text-[11px] font-mono truncate" :class="store.theme === 'light' ? 'text-zinc-500' : 'text-zinc-400'">
            {{ store.externalEditorPath || "未指定（将使用系统默认关联程序打开）" }}
          </p>
        </div>

        <!-- 7. 关于与引擎技术规格 -->
        <div
          class="pt-4 border-t"
          :class="store.theme === 'light' ? 'border-zinc-200' : 'border-zinc-800'"
        >
          <div
            class="flex items-center justify-between text-xs mb-2"
            :class="store.theme === 'light' ? 'text-zinc-500' : 'text-zinc-400'"
          >
            <span
              class="font-semibold"
              :class="store.theme === 'light' ? 'text-zinc-900' : 'text-zinc-100'"
            >
              {{ t.settings.about }}
            </span>
            <span
              class="font-mono px-2 py-0.5 rounded border text-[10px]"
              :class="[
                store.theme === 'light'
                  ? 'bg-zinc-100 border-zinc-200 text-zinc-600'
                  : 'bg-[#202026] border-[#2E2E36] text-zinc-400'
              ]"
            >
              PhotoSelect v1.4.1 • URL Time
            </span>
          </div>
          <p
            class="text-[11px] leading-relaxed"
            :class="store.theme === 'light' ? 'text-zinc-500' : 'text-zinc-400'"
          >
            {{ t.settings.engineDesc }}
          </p>
          <div class="flex items-center gap-2 pt-2.5">
            <button
              @click="closeModal(); store.openWhatsNew()"
              class="flex items-center space-x-1.5 px-3 py-1.5 rounded-lg border text-[11px] font-medium transition-colors cursor-pointer"
              :class="
                store.theme === 'light'
                  ? 'border-zinc-300 hover:bg-zinc-100 text-zinc-700'
                  : 'border-[#32323A] hover:bg-[#25252D] text-zinc-300'
              "
            >
              <Sparkles class="w-3 h-3 text-[#0A84FF]" />
              <span>查看本版更新</span>
            </button>
            <button
              @click="closeModal(); store.openOnboarding()"
              class="flex items-center space-x-1.5 px-3 py-1.5 rounded-lg border text-[11px] font-medium transition-colors cursor-pointer"
              :class="
                store.theme === 'light'
                  ? 'border-zinc-300 hover:bg-zinc-100 text-zinc-700'
                  : 'border-[#32323A] hover:bg-[#25252D] text-zinc-300'
              "
            >
              <BookOpen class="w-3 h-3 text-emerald-400" />
              <span>重看新手向导</span>
            </button>
          </div>
        </div>
      </div>

      <!-- 模态框底部 -->
      <div
        class="h-14 px-6 border-t flex items-center justify-end"
        :class="[
          store.theme === 'light'
            ? 'bg-zinc-50 border-zinc-200'
            : 'bg-[#141416] border-[#26262C]'
        ]"
      >
        <button
          @click="closeModal"
          class="px-6 py-2 rounded-xl font-medium text-xs tracking-wide transition-all shadow-sm active:scale-95 cursor-pointer"
          :class="[
            store.theme === 'light'
              ? 'bg-zinc-900 hover:bg-zinc-800 text-white'
              : 'bg-zinc-100 hover:bg-white text-zinc-900'
          ]"
        >
          {{ t.settings.close }}
        </button>
      </div>
    </div>
  </div>
</template>
