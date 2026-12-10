<script setup lang="ts">
import { computed, onMounted, onUnmounted } from "vue";
import {
  FolderOpen,
  Keyboard,
  Eye,
  Users,
  Layers,
  Download,
  ChevronLeft,
  ChevronRight,
  X,
  Sparkles,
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
      { key: "← / →", text: "切换上一张 / 下一张，底部胶片栏支持鼠标滚轮与侧滚轮" },
    ],
    icon: Keyboard,
    accentBg: "bg-[#30D158]/15 border-[#30D158]/30",
    accentText: "text-[#30D158]",
  },
  {
    title: "WebGL 2.0 锐度 & 人眼对焦",
    subtitle: "100% 原生像素放大、峰值对焦与双眼特写",
    description:
      "主视口基于 WebGL 2.0 硬件加速渲染。可随时开启右上角「峰值对焦」看清合焦边缘，或开启「人眼追踪」自动裁切人物双眼特写并评估锐度。",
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
    subtitle: "AI 端侧识别人物聚类，一键留优汰次",
    description:
      "右侧检视面板集成「高速连拍聚合」、「同主体去重」与「人物聚类 (按人找图)」。点击「识别人物」即可在本地生成人物头像列表，点击头像一键筛选该人物的所有照片。",
    tips: [
      { text: "默认优先调度 DirectML GPU / NPU 加速，可在设置中实时切换算力后端" },
      { text: "连拍组支持一键「保留最佳帧并淘汰其余」" },
    ],
    icon: Users,
    accentBg: "bg-[#BF5AF2]/15 border-[#BF5AF2]/30",
    accentText: "text-[#BF5AF2]",
  },
  {
    title: "多视图对比与分组折叠",
    subtitle: "单图精看 · 网格总览 · 双图对比 · 3D 分组折叠",
    description:
      "顶部中央分段控件支持一键切换视图。选中基准图后按住 Ctrl/Cmd 点击第二张图即可进入双图同步缩放对比，或开启「分组折叠」把连拍叠成一张卡片。",
    tips: [
      { key: "E / G / C", text: "切换 单图 / 网格 / 双图对比 模式" },
      { key: "S", text: "对比模式下快速左右互换 A / B 照片" },
    ],
    icon: Layers,
    accentBg: "bg-[#FF9F0A]/15 border-[#FF9F0A]/30",
    accentText: "text-[#FF9F0A]",
  },
  {
    title: "无损流转导出 & XMP 同步",
    subtitle: "看 JPG 筛选，导出同名 RAW，无缝衔接 Lightroom",
    description:
      "初筛完成后点击右上角蓝色「导出」按钮，支持仅导出同名 RAW、RAW+JPG 双导出或按视频/照片分目录归类，并支持生成 Adobe Lightroom Classic 标准 .xmp 侧车文件。",
    tips: [
      { key: "?", text: "随时点击顶部工具栏右上角问号按钮可重新打开本引导" },
    ],
    icon: Download,
    accentBg: "bg-[#0A84FF]/15 border-[#0A84FF]/30",
    accentText: "text-[#0A84FF]",
  },
];

const currentStep = computed(() => steps[store.onboardingStep] || steps[0]);
const isFirst = computed(() => store.onboardingStep === 0);
const isLast = computed(() => store.onboardingStep >= steps.length - 1);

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
      <!-- 顶部栏：徽章 + 步数 + 关闭 -->
      <div
        class="px-6 pt-5 pb-3 flex items-center justify-between border-b"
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

        <!-- 快捷技巧卡片 -->
        <div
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
