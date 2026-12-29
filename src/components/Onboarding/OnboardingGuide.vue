<script setup lang="ts">
import { computed, onMounted, onUnmounted } from "vue";
import {
  FolderOpen,
  Keyboard,
  Eye,
  Users,
  Cpu,
  Download,
  ChevronLeft,
  ChevronRight,
  X,
  Sparkles,
  CheckCircle2,
  ArrowUpRight,
} from "lucide-vue-next";
import { usePhotoStore } from "../../stores/photoStore";

const store = usePhotoStore();

interface GuideStep {
  title: string;
  subtitle: string;
  description: string;
  tips: { key?: string; text: string }[];
  icon: any;
  accentBg: string;
  accentText: string;
  showModelChoice?: boolean;
}

const steps: GuideStep[] = [
  {
    title: "零导入即开即看",
    subtitle: "直连 SD 卡 / 本地文件夹，RAW + JPG 智能绑定",
    description:
      "无需漫长的拷贝入库与预览转码，点击左上角「打开目录」或直接将存储卡/文件夹拖入窗口，即可毫秒级浏览原生 RAW 与 JPG。",
    tips: [
      { key: "Ctrl + O", text: "快速选择摄影目录" },
      { text: "同名 RAW + JPG 自动合并为一张资产卡片，评级导出同生共死" },
    ],
    icon: FolderOpen,
    accentBg: "bg-[#0A84FF]/15 border-[#0A84FF]/30",
    accentText: "text-[#0A84FF]",
  },
  {
    title: "全键盘暗房盲操",
    subtitle: "左手标旗评星、右手切换，10 分钟初筛上千张",
    description:
      "在单图或网格视图中支持全键盘极速裁决。开启顶部「自动推进」后，每次打标自动跳至下一张，双手无需离开键盘。",
    tips: [
      { key: "P / X / U", text: "留用 (Pick) / 淘汰 (Reject) / 取消标记" },
      { key: "1 - 5 / 0", text: "评定 1–5 星或清零星级" },
      { key: "← / →", text: "切换上一张 / 下一张，底部胶片栏支持滚轮与双指滑动" },
    ],
    icon: Keyboard,
    accentBg: "bg-[#30D158]/15 border-[#30D158]/30",
    accentText: "text-[#30D158]",
  },
  {
    title: "高精度人眼对焦 & 竖拍校正",
    subtitle: "96×96 多尺度光学神经网 · 远景滑窗 + 局部精修",
    description:
      "升级版 EyeMicroFocusNet v2.1 配合 EXIF 竖拍方向自动校正与 YuNet 2×2 重叠滑窗，精准定位双眼特写并可靠区分合焦锐利与轻微跑焦。",
    tips: [
      { key: "双击 / Z", text: "瞬时切换 100% 原生像素锐度检视" },
      { text: "点击人眼特写小卡，主画面自动精准居中吸附至对应眼部" },
    ],
    icon: Eye,
    accentBg: "bg-[#64D2FF]/15 border-[#64D2FF]/30",
    accentText: "text-[#64D2FF]",
  },
  {
    title: "连拍聚合 & 按人找图",
    subtitle: "SFace 五点仿射对齐，歪头/侧脸聚类更准",
    description:
      "右侧检视面板集成「高速连拍聚合」、「同主体去重」与「人物聚类」。本地生成人物头像列表，一键筛选该人物的所有照片。",
    tips: [
      { text: "自动优先调度 DirectML GPU / Intel NPU 加速，也可随时在设置切换" },
      { text: "对比模式下按住 Ctrl/Cmd 点击第二张即可双图同步缩放对比（S 互换）" },
    ],
    icon: Users,
    accentBg: "bg-[#BF5AF2]/15 border-[#BF5AF2]/30",
    accentText: "text-[#BF5AF2]",
  },
  {
    title: "双模型 AI 选片（按需开启）",
    subtitle: "内置极速小模型默认就绪 · 增强大模型自由选装",
    description:
      "软件默认内置轻量化小模型，开箱即用、零联网、零额外占用；如需深度构图/表情判断与中文选片理由，可随时前往设置下载本地 Qwen 或 Gemma 增强模型。",
    tips: [],
    icon: Cpu,
    accentBg: "bg-[#FF9F0A]/15 border-[#FF9F0A]/30",
    accentText: "text-[#FF9F0A]",
    showModelChoice: true,
  },
  {
    title: "无损流转导出 & XMP 同步",
    subtitle: "看 JPG 筛选，导出同名 RAW，无缝衔接 Lightroom",
    description:
      "初筛完成后点击右上角蓝色「导出」按钮，支持仅导出同名 RAW、RAW+JPG 双导出或按视频/照片分目录归类，并支持生成标准 .xmp 侧车文件。",
    tips: [
      { key: "?", text: "随时点击顶部工具栏右上角问号按钮可重新打开本向导" },
      { text: "系统设置「关于」中可随时查看当前版本更新亮点" },
    ],
    icon: Download,
    accentBg: "bg-[#0A84FF]/15 border-[#0A84FF]/30",
    accentText: "text-[#0A84FF]",
  },
];

const currentStep = computed(() => steps[store.onboardingStep] || steps[0]);
const isFirst = computed(() => store.onboardingStep === 0);
const isLast = computed(() => store.onboardingStep >= steps.length - 1);
const progressPct = computed(() => ((store.onboardingStep + 1) / steps.length) * 100);

const prevStep = () => {
  if (!isFirst.value) store.onboardingStep -= 1;
};

const nextStep = () => {
  if (isLast.value) {
    store.completeOnboarding();
  } else {
    store.onboardingStep += 1;
  }
};

const goDownloadEnhanced = () => {
  store.completeOnboarding();
  store.openSettingsSection("dual-model");
};

const handleKeydown = (e: KeyboardEvent) => {
  if (!store.onboardingOpen) return;
  if (e.key === "Escape") {
    e.preventDefault();
    store.completeOnboarding();
  } else if (e.key === "ArrowRight" || e.key === "Enter") {
    e.preventDefault();
    nextStep();
  } else if (e.key === "ArrowLeft") {
    e.preventDefault();
    prevStep();
  }
};

onMounted(() => {
  window.addEventListener("keydown", handleKeydown, true);
});

onUnmounted(() => {
  window.removeEventListener("keydown", handleKeydown, true);
});
</script>

<template>
  <div
    class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/60 backdrop-blur-md select-none"
    @click.self="store.completeOnboarding"
  >
    <div
      class="w-full max-w-lg rounded-3xl border overflow-hidden transition-all duration-200"
      :class="
        store.theme === 'light'
          ? 'bg-white/95 border-black/[0.08] text-[#1C1C1E] shadow-[0_24px_64px_rgba(0,0,0,0.18)]'
          : 'bg-[#1C1C1E]/92 backdrop-blur-2xl backdrop-saturate-150 border-white/[0.12] text-[#F5F5F7] shadow-[0_24px_64px_rgba(0,0,0,0.65)]'
      "
    >
      <!-- 顶部细进度条 -->
      <div class="h-0.5 w-full" :class="store.theme === 'light' ? 'bg-black/[0.05]' : 'bg-white/[0.06]'">
        <div
          class="h-full bg-[#0A84FF] transition-all duration-300"
          :style="{ width: `${progressPct}%` }"
        ></div>
      </div>

      <!-- 顶部栏：徽章 + 步数 + 关闭 -->
      <div
        class="px-6 pt-4 pb-3 flex items-center justify-between border-b"
        :class="store.theme === 'light' ? 'border-black/[0.06]' : 'border-white/[0.07]'"
      >
        <div class="flex items-center space-x-2">
          <Sparkles class="w-4 h-4 text-[#0A84FF]" />
          <span class="text-xs font-semibold tracking-tight">PhotoSelect 新手向导</span>
          <span
            class="px-2 py-0.5 rounded-full text-[10px] font-mono"
            :class="store.theme === 'light' ? 'bg-black/[0.05] text-[#636366]' : 'bg-white/[0.08] text-[#98989D]'"
          >
            {{ store.onboardingStep + 1 }} / {{ steps.length }}
          </span>
        </div>

        <button
          @click="store.completeOnboarding"
          class="p-1.5 rounded-full transition-colors cursor-pointer"
          :class="store.theme === 'light' ? 'hover:bg-black/[0.06] text-[#636366]' : 'hover:bg-white/[0.1] text-[#8E8E93] hover:text-white'"
          title="关闭引导 (Esc)"
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      <!-- 主体内容区 -->
      <div class="p-6 space-y-5">
        <div class="flex items-start space-x-4">
          <div
            class="w-12 h-12 rounded-2xl border flex items-center justify-center flex-shrink-0"
            :class="currentStep.accentBg"
          >
            <component :is="currentStep.icon" class="w-6 h-6" :class="currentStep.accentText" />
          </div>
          <div class="min-w-0">
            <h3 class="text-lg font-semibold tracking-tight">
              {{ currentStep.title }}
            </h3>
            <p
              class="text-xs mt-0.5 font-medium"
              :class="store.theme === 'light' ? 'text-[#636366]' : 'text-[#AEAEB2]'"
            >
              {{ currentStep.subtitle }}
            </p>
          </div>
        </div>

        <p
          class="text-[13px] leading-relaxed"
          :class="store.theme === 'light' ? 'text-[#3A3A3C]' : 'text-[#D1D1D6]'"
        >
          {{ currentStep.description }}
        </p>

        <!-- 双模型选择卡片（仅在第 5 步显示） -->
        <div v-if="currentStep.showModelChoice" class="grid grid-cols-1 gap-2.5">
          <div
            class="p-3.5 rounded-2xl border flex items-start justify-between gap-3"
            :class="
              store.theme === 'light'
                ? 'bg-emerald-50/80 border-emerald-200'
                : 'bg-emerald-500/10 border-emerald-500/30'
            "
          >
            <div class="min-w-0">
              <div class="flex items-center space-x-1.5">
                <CheckCircle2 class="w-3.5 h-3.5 text-emerald-400" />
                <span class="text-xs font-semibold">内置轻量小模型（已就绪）</span>
              </div>
              <p
                class="text-[11px] mt-1 leading-relaxed"
                :class="store.theme === 'light' ? 'text-emerald-900/75' : 'text-[#AEAEB2]'"
              >
                YuNet + EyeMicroFocusNet v2.1 + SFace，0.4–2ms 离线运行，无需下载即可完整使用。
              </p>
            </div>
            <span class="text-[10px] font-mono px-2 py-0.5 rounded-full bg-emerald-500/20 text-emerald-400 flex-shrink-0">
              默认
            </span>
          </div>

          <button
            @click="goDownloadEnhanced"
            class="p-3.5 rounded-2xl border flex items-start justify-between gap-3 text-left transition-all cursor-pointer group"
            :class="
              store.theme === 'light'
                ? 'bg-purple-50/70 hover:bg-purple-50 border-purple-200'
                : 'bg-purple-500/10 hover:bg-purple-500/15 border-purple-500/30'
            "
          >
            <div class="min-w-0">
              <div class="flex items-center space-x-1.5">
                <Cpu class="w-3.5 h-3.5 text-purple-400" />
                <span class="text-xs font-semibold">按需下载增强大模型（Qwen / Gemma）</span>
              </div>
              <p
                class="text-[11px] mt-1 leading-relaxed"
                :class="store.theme === 'light' ? 'text-purple-900/75' : 'text-[#AEAEB2]'"
              >
                通过本地 Ollama 下载 ~3.2 GB 视觉小模型，与内置 ONNX 锐度融合做美学选片。
              </p>
            </div>
            <ArrowUpRight class="w-4 h-4 text-purple-400 flex-shrink-0 mt-0.5 group-hover:translate-x-0.5 group-hover:-translate-y-0.5 transition-transform" />
          </button>
        </div>

        <!-- 快捷技巧卡片 -->
        <div
          v-else-if="currentStep.tips.length"
          class="rounded-2xl p-3.5 space-y-2 border"
          :class="
            store.theme === 'light'
              ? 'bg-black/[0.03] border-black/[0.06]'
              : 'bg-white/[0.04] border-white/[0.07]'
          "
        >
          <div
            v-for="(tip, idx) in currentStep.tips"
            :key="idx"
            class="flex items-start space-x-2.5 text-xs"
          >
            <kbd
              v-if="tip.key"
              class="px-2 py-0.5 rounded-md font-mono text-[10px] font-semibold flex-shrink-0 border"
              :class="
                store.theme === 'light'
                  ? 'bg-white border-black/[0.12] text-[#1C1C1E] shadow-xs'
                  : 'bg-black/40 border-white/[0.12] text-[#64D2FF]'
              "
            >
              {{ tip.key }}
            </kbd>
            <span
              v-else
              class="w-1.5 h-1.5 rounded-full bg-[#0A84FF] mt-1.5 flex-shrink-0 ml-1"
            ></span>
            <span :class="store.theme === 'light' ? 'text-[#3A3A3C]' : 'text-[#AEAEB2]'">
              {{ tip.text }}
            </span>
          </div>
        </div>
      </div>

      <!-- 底部步骤指示器与操作按钮 -->
      <div
        class="px-6 py-4 flex items-center justify-between border-t"
        :class="store.theme === 'light' ? 'border-black/[0.06] bg-black/[0.02]' : 'border-white/[0.07] bg-black/20'"
      >
        <div class="flex items-center space-x-1.5">
          <button
            v-for="(_, idx) in steps"
            :key="idx"
            @click="store.onboardingStep = idx"
            class="h-1.5 rounded-full transition-all duration-200 cursor-pointer"
            :class="
              idx === store.onboardingStep
                ? 'w-5 bg-[#0A84FF]'
                : store.theme === 'light'
                ? 'w-1.5 bg-black/15 hover:bg-black/30'
                : 'w-1.5 bg-white/20 hover:bg-white/40'
            "
            :title="`第 ${idx + 1} 步`"
          ></button>
        </div>

        <div class="flex items-center space-x-2">
          <button
            @click="store.completeOnboarding"
            class="px-3 py-1.5 rounded-full text-xs font-medium transition-colors cursor-pointer"
            :class="store.theme === 'light' ? 'text-[#636366] hover:bg-black/[0.05]' : 'text-[#8E8E93] hover:text-white hover:bg-white/[0.08]'"
          >
            跳过
          </button>

          <button
            v-if="!isFirst"
            @click="prevStep"
            class="flex items-center space-x-1 px-3.5 py-1.5 rounded-full text-xs font-medium border transition-all cursor-pointer"
            :class="
              store.theme === 'light'
                ? 'bg-white border-black/[0.1] text-[#1C1C1E] hover:bg-black/[0.04]'
                : 'bg-white/[0.08] border-white/[0.1] text-[#F5F5F7] hover:bg-white/[0.14]'
            "
          >
            <ChevronLeft class="w-3.5 h-3.5" />
            <span>上一步</span>
          </button>

          <button
            @click="nextStep"
            class="flex items-center space-x-1 px-4 py-1.5 rounded-full text-xs font-semibold bg-[#0A84FF] hover:bg-[#0077ED] text-white shadow-[0_4px_14px_rgba(10,132,255,0.35),inset_0_1px_0_rgba(255,255,255,0.2)] active:scale-[0.97] transition-all cursor-pointer"
          >
            <span>{{ isLast ? '开始选片' : '下一步' }}</span>
            <ChevronRight v-if="!isLast" class="w-3.5 h-3.5" />
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
