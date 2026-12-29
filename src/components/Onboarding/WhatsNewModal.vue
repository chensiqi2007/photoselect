<script setup lang="ts">
import { onMounted, onUnmounted } from "vue";
import {
  Sparkles,
  Eye,
  Cpu,
  ShieldCheck,
  Users,
  X,
  ArrowRight,
  BookOpen,
} from "lucide-vue-next";
import { usePhotoStore } from "../../stores/photoStore";

const store = usePhotoStore();

const highlights = [
  {
    icon: Eye,
    color: "bg-emerald-500/15 border-emerald-500/30 text-emerald-400",
    title: "EyeFocusPro 增强双头人眼模型",
    badge: "95.00% Acc",
    desc: "融合 ConvNeXt-Base 视觉骨干、DoG MTF 光学物理特征与双视角水平翻转 TTA，Macro-F1 达 95.00%、Triplet 排序 100%、严重误判 0；同时完整保留 366KB 极速内置小模型。",
  },
  {
    icon: Cpu,
    color: "bg-purple-500/15 border-purple-500/30 text-purple-400",
    title: "CullingPro 多任务自动选片 & 4GB+ 本地 VLM",
    badge: "100% BestShot",
    desc: "新增 224×224 ConvNeXt-Base 多任务选片模型（语义聚类 F1 较旧版 +8.44%，Best-Shot 100%），并支持在设置中按需下载 Qwen3-VL / Qwen2.5-VL / Gemma 3，加入闭眼/脱焦确定性防误选校准。",
  },
  {
    icon: Users,
    color: "bg-amber-500/15 border-amber-500/30 text-amber-400",
    title: "YuNet + SFace 抗漂移人物聚类升级",
    badge: "100% F1",
    desc: "采用强置信度建簇、侧脸安全 5 点几何校验与完全连接同图互斥聚类，彻底杜绝跨人物雪球误合并，EXIF 竖拍与远景滑窗人脸召回率 100%。",
  },
  {
    icon: ShieldCheck,
    color: "bg-sky-500/15 border-sky-500/30 text-sky-400",
    title: "商业级 .psm v1 加密模型容器",
    badge: "AES-256-GCM",
    desc: "全部私有与商用分发模型均采用 AES-256-GCM + HKDF-SHA256 独立派生密钥封装，运行时仅在 Zeroizing 安全内存内瞬态解密并自动擦除。",
  },
];

const goToEnhancedModels = () => {
  store.dismissWhatsNew();
  store.openSettingsSection("dual-model");
};

const openGuide = () => {
  store.dismissWhatsNew();
  store.openOnboarding();
};

const handleKeydown = (e: KeyboardEvent) => {
  if (!store.whatsNewOpen) return;
  if (e.key === "Escape" || e.key === "Enter") {
    e.preventDefault();
    store.dismissWhatsNew();
  }
};

onMounted(() => window.addEventListener("keydown", handleKeydown, true));
onUnmounted(() => window.removeEventListener("keydown", handleKeydown, true));
</script>

<template>
  <div
    class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/60 backdrop-blur-md select-none"
    @click.self="store.dismissWhatsNew"
  >
    <div
      class="w-full max-w-xl rounded-3xl border overflow-hidden transition-all duration-200"
      :class="
        store.theme === 'light'
          ? 'bg-white/95 border-black/[0.08] text-[#1C1C1E] shadow-[0_24px_64px_rgba(0,0,0,0.18)]'
          : 'bg-[#1C1C1E]/94 backdrop-blur-2xl backdrop-saturate-150 border-white/[0.12] text-[#F5F5F7] shadow-[0_24px_64px_rgba(0,0,0,0.65)]'
      "
    >
      <!-- 顶部标头 -->
      <div
        class="px-6 pt-5 pb-4 flex items-start justify-between border-b"
        :class="store.theme === 'light' ? 'border-black/[0.06]' : 'border-white/[0.07]'"
      >
        <div>
          <div class="flex items-center space-x-2">
            <Sparkles class="w-4 h-4 text-[#0A84FF]" />
            <span class="text-sm font-semibold tracking-tight">PhotoSelect 已更新</span>
            <span
              class="px-2 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-[#0A84FF]/15 text-[#64D2FF] border border-[#0A84FF]/30"
            >
              <template v-if="store.whatsNewPreviousVersion">
                v{{ store.whatsNewPreviousVersion }} → v{{ store.appVersion }}
              </template>
              <template v-else>v{{ store.appVersion }}</template>
            </span>
          </div>
          <p
            class="text-xs mt-1"
            :class="store.theme === 'light' ? 'text-[#636366]' : 'text-[#98989D]'"
          >
            v1.5.0 全面升级双模型 AI 选片、抗漂移人物聚类与商业加密容器
          </p>
        </div>
        <button
          @click="store.dismissWhatsNew"
          class="p-1.5 rounded-full transition-colors cursor-pointer"
          :class="
            store.theme === 'light'
              ? 'hover:bg-black/[0.06] text-[#636366]'
              : 'hover:bg-white/[0.1] text-[#8E8E93] hover:text-white'
          "
          title="关闭提示 (Esc)"
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      <!-- 更新亮点卡片 -->
      <div class="p-5 space-y-2.5 max-h-[60vh] overflow-y-auto">
        <div
          v-for="item in highlights"
          :key="item.title"
          class="p-3.5 rounded-2xl border flex items-start space-x-3.5"
          :class="
            store.theme === 'light'
              ? 'bg-black/[0.025] border-black/[0.06]'
              : 'bg-white/[0.04] border-white/[0.07]'
          "
        >
          <div
            class="w-9 h-9 rounded-xl border flex items-center justify-center flex-shrink-0"
            :class="item.color"
          >
            <component :is="item.icon" class="w-4 h-4" />
          </div>
          <div class="min-w-0 flex-1">
            <div class="flex items-center justify-between gap-2">
              <h4 class="text-xs font-semibold tracking-tight">{{ item.title }}</h4>
              <span
                class="text-[10px] font-mono px-1.5 py-0.5 rounded-md flex-shrink-0 border"
                :class="
                  store.theme === 'light'
                    ? 'bg-white border-black/[0.08] text-[#3A3A3C]'
                    : 'bg-black/30 border-white/[0.1] text-[#D1D1D6]'
                "
              >
                {{ item.badge }}
              </span>
            </div>
            <p
              class="text-[11px] leading-relaxed mt-1"
              :class="store.theme === 'light' ? 'text-[#636366]' : 'text-[#AEAEB2]'"
            >
              {{ item.desc }}
            </p>
          </div>
        </div>
      </div>

      <!-- 底部操作栏 -->
      <div
        class="px-6 py-4 flex flex-wrap items-center justify-between gap-2 border-t"
        :class="
          store.theme === 'light'
            ? 'border-black/[0.06] bg-black/[0.02]'
            : 'border-white/[0.07] bg-black/20'
        "
      >
        <button
          @click="openGuide"
          class="flex items-center space-x-1.5 px-3 py-1.5 rounded-full text-xs font-medium transition-colors cursor-pointer"
          :class="
            store.theme === 'light'
              ? 'text-[#636366] hover:bg-black/[0.05]'
              : 'text-[#98989D] hover:text-white hover:bg-white/[0.08]'
          "
        >
          <BookOpen class="w-3.5 h-3.5" />
          <span>重看新手向导</span>
        </button>

        <div class="flex items-center space-x-2">
          <button
            @click="goToEnhancedModels"
            class="flex items-center space-x-1.5 px-3.5 py-1.5 rounded-full text-xs font-medium border transition-all cursor-pointer"
            :class="
              store.theme === 'light'
                ? 'bg-purple-50 border-purple-200 text-purple-700 hover:bg-purple-100'
                : 'bg-purple-500/15 border-purple-500/35 text-purple-300 hover:bg-purple-500/25'
            "
          >
            <span>配置增强模型</span>
            <ArrowRight class="w-3.5 h-3.5" />
          </button>

          <button
            @click="store.dismissWhatsNew"
            class="px-4 py-1.5 rounded-full text-xs font-semibold bg-[#0A84FF] hover:bg-[#0077ED] text-white shadow-[0_4px_14px_rgba(10,132,255,0.35),inset_0_1px_0_rgba(255,255,255,0.2)] active:scale-[0.97] transition-all cursor-pointer"
          >
            开始选片
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
