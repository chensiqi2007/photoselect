<script setup lang="ts">
import { ref, computed, watch, nextTick, onMounted, onUnmounted } from "vue";
import {
  Check,
  X,
  Star,
  ZoomIn,
  ZoomOut,
  RotateCcw,
  Layers,
  ChevronRight,
  Users,
  User,
  UserX,
  CalendarDays,
  ChevronsDownUp,
  ChevronsUpDown,
  Sparkles,
  Loader2,
} from "lucide-vue-next";
import { usePhotoStore } from "../../stores/photoStore";
import { useI18n } from "../../i18n";
import type { GridGroupBy, GridSection } from "../../types/photo";
import GridPhotoCard from "./GridPhotoCard.vue";

const store = usePhotoStore();
const { t } = useI18n();
const gridContainerRef = ref<HTMLElement | null>(null);

const groupOptions = computed<{ value: GridGroupBy; label: string }[]>(() => [
  { value: "none", label: t.value.grid.groupNone },
  { value: "person", label: t.value.grid.groupPerson },
  { value: "cluster", label: t.value.grid.groupCluster },
  { value: "date", label: t.value.grid.groupDate },
]);

const sectionTitle = (s: GridSection): string => {
  switch (s.kind) {
    case "person":
      return s.label;
    case "group_shot":
      return t.value.grid.groupShot;
    case "no_person":
      return t.value.grid.noPerson;
    case "burst":
      return t.value.grid.burstTitle.replace("{0}", s.label);
    case "subject":
      return t.value.grid.subjectTitle.replace("{0}", s.label);
    case "single":
      return t.value.grid.singles;
    case "date":
      return s.label;
    case "unknown_date":
      return t.value.grid.unknownDate;
  }
};

const handleClusterPersons = async () => {
  try {
    const clusters = await store.clusterPersons(0.42);
    store.showToast(`已识别 ${clusters.length} 位人物`);
  } catch (err) {
    store.showToast(`人物识别失败: ${String(err)}`);
  }
};

const handleClusterBursts = async () => {
  try {
    const clusters = await store.clusterBursts({
      threshold_ms: 500,
      min_burst_count: 2,
      auto_flag_best: false,
    });
    store.showToast(`已聚合 ${clusters.length} 组连拍`);
  } catch (err) {
    store.showToast(`连拍聚合失败: ${String(err)}`);
  }
};

const handleAnalyzeSimilarity = async () => {
  try {
    const clusters = await store.detectSimilarityAndDuplicates();
    store.showToast(`已识别 ${clusters.length} 组同主体`);
  } catch (err) {
    store.showToast(`同主体分析失败: ${String(err)}`);
  }
};

// 缩放滚轮监听 (非 passive，拦截默认网页缩放并缩放网格卡片)
const handleWheel = (e: WheelEvent) => {
  if (e.ctrlKey || e.metaKey) {
    e.preventDefault();
    const delta = e.deltaY < 0 ? 16 : -16;
    store.setGridItemSize(store.gridItemSize + delta);
  }
};

// 键盘跳组或切换选中后自动滚动到目标卡片
watch(
  () => store.selectedIndex,
  async (idx) => {
    await nextTick();
    const container = gridContainerRef.value;
    if (!container) return;
    const el = container.querySelector(`[data-grid-index="${idx}"]`);
    if (el instanceof HTMLElement) {
      el.scrollIntoView({ block: "nearest", behavior: "smooth" });
    }
  }
);

onMounted(() => {
  if (gridContainerRef.value) {
    gridContainerRef.value.addEventListener("wheel", handleWheel, {
      passive: false,
    });
  }
});

onUnmounted(() => {
  if (gridContainerRef.value) {
    gridContainerRef.value.removeEventListener("wheel", handleWheel);
  }
});
</script>

<template>
  <div class="w-full h-full flex flex-col bg-[#141416] select-none overflow-hidden transition-colors">
    <!-- 主网格滚动容器 -->
    <div
      ref="gridContainerRef"
      class="flex-1 overflow-y-auto px-4 md:px-6 pb-6 scroll-smooth"
    >
      <!-- 吸顶分组工具栏 (固定 44px 高度，与分组标题 sticky top-[44px] 精确衔接) -->
      <div
        class="sticky top-0 z-30 h-11 -mx-4 md:-mx-6 px-4 md:px-6 mb-4 bg-[#141416]/90 backdrop-blur-xl border-b border-white/[0.06] flex items-center justify-between gap-2 overflow-x-auto"
      >
        <div class="flex items-center gap-2 shrink-0">
          <span class="text-[11px] font-medium text-[#8E8E93]">{{ t.grid.groupBy }}</span>
          <div class="flex items-center bg-black/40 p-0.5 rounded-[10px] border border-white/[0.06] shadow-inner">
            <button
              v-for="opt in groupOptions"
              :key="opt.value"
              @click="store.setGridGroupBy(opt.value)"
              :class="[
                'px-2.5 py-1 rounded-[7px] text-[11px] font-medium transition-all duration-150 cursor-pointer whitespace-nowrap',
                store.gridGroupBy === opt.value
                  ? 'bg-[#3A3A3C]/90 text-white shadow-[0_1px_3px_rgba(0,0,0,0.35),inset_0_1px_0_rgba(255,255,255,0.12)] font-semibold'
                  : 'text-[#8E8E93] hover:text-[#F5F5F7]',
              ]"
            >
              {{ opt.label }}
            </button>
          </div>
        </div>

        <div class="flex items-center gap-2 shrink-0">
          <!-- 一键筛出所有最佳照片 -->
          <button
            v-if="store.groups.length > 0"
            @click="store.selectAllBestPhotos()"
            :disabled="store.isPickingAllBest"
            class="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-amber-400/20 hover:bg-amber-400/30 text-amber-300 border border-amber-400/35 text-[11px] font-semibold cursor-pointer disabled:opacity-50 transition-all whitespace-nowrap"
            :title="t.grid.pickAllBestTip"
          >
            <Loader2 v-if="store.isPickingAllBest" class="w-3 h-3 animate-spin" />
            <Sparkles v-else class="w-3 h-3" />
            <span>{{ store.isPickingAllBest ? t.grid.pickingAllBest : t.grid.pickAllBest }}</span>
          </button>

          <!-- 尚未识别人物提示与快捷按钮 -->
          <template v-if="store.gridGroupBy === 'person' && store.personClusters.length === 0 && store.groups.length > 0">
            <span class="text-[11px] text-[#8E8E93] hidden sm:inline">{{ t.grid.personNotClustered }}</span>
            <button
              @click="handleClusterPersons"
              :disabled="store.isClusteringPersons"
              class="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-[#30D158]/20 hover:bg-[#30D158]/30 text-[#30D158] border border-[#30D158]/35 text-[11px] font-medium cursor-pointer disabled:opacity-50 transition-all"
            >
              <Sparkles class="w-3 h-3" />
              <span>{{ store.isClusteringPersons ? '...' : t.grid.runPersonCluster }}</span>
            </button>
          </template>

          <!-- 尚未聚类连拍/同主体提示与快捷按钮 -->
          <template
            v-if="
              store.gridGroupBy === 'cluster' &&
              store.burstClusters.length === 0 &&
              store.subjectClusters.length === 0 &&
              store.groups.length > 0
            "
          >
            <span class="text-[11px] text-[#8E8E93] hidden lg:inline">{{ t.grid.clusterNotRun }}</span>
            <button
              @click="handleClusterBursts"
              :disabled="store.isBurstClustering"
              class="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-purple-500/20 hover:bg-purple-500/30 text-purple-300 border border-purple-500/35 text-[11px] font-medium cursor-pointer disabled:opacity-50 transition-all"
            >
              <Layers class="w-3 h-3" />
              <span>{{ store.isBurstClustering ? '...' : t.grid.runBurstCluster }}</span>
            </button>
            <button
              @click="handleAnalyzeSimilarity"
              :disabled="store.isAnalyzingSimilarity"
              class="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-blue-500/20 hover:bg-blue-500/30 text-blue-300 border border-blue-500/35 text-[11px] font-medium cursor-pointer disabled:opacity-50 transition-all"
            >
              <Sparkles class="w-3 h-3" />
              <span>{{ store.isAnalyzingSimilarity ? '...' : t.grid.runSimilarity }}</span>
            </button>
          </template>

          <!-- 全部折叠 / 全部展开 -->
          <template v-if="store.gridGroupBy !== 'none' && store.gridSections.length > 0">
            <div class="h-4 w-[1px] bg-white/[0.08]"></div>
            <button
              @click="store.collapseAllSections()"
              class="inline-flex items-center gap-1 px-2 py-1 rounded-lg bg-white/[0.05] hover:bg-white/[0.1] text-[#D1D1D6] border border-white/[0.08] text-[11px] font-medium cursor-pointer transition-all"
              :title="t.grid.collapseAll"
            >
              <ChevronsDownUp class="w-3 h-3" />
              <span>{{ t.grid.collapseAll }}</span>
            </button>
            <button
              @click="store.expandAllSections()"
              class="inline-flex items-center gap-1 px-2 py-1 rounded-lg bg-white/[0.05] hover:bg-white/[0.1] text-[#D1D1D6] border border-white/[0.08] text-[11px] font-medium cursor-pointer transition-all"
              :title="t.grid.expandAll"
            >
              <ChevronsUpDown class="w-3 h-3" />
              <span>{{ t.grid.expandAll }}</span>
            </button>
          </template>
        </div>
      </div>

      <!-- 模式 A: 不分组 (平铺网格) -->
      <div
        v-if="store.gridGroupBy === 'none'"
        class="grid gap-4 transition-all duration-150 ease-out"
        :style="{
          gridTemplateColumns: `repeat(auto-fill, minmax(${store.gridItemSize}px, 1fr))`,
        }"
      >
        <GridPhotoCard
          v-for="(photo, index) in store.filteredGroups"
          :key="photo.id"
          :photo="photo"
          :index="index"
        />
      </div>

      <!-- 模式 B: 分区折叠显示 (人物 / 连拍·同主体 / 日期) -->
      <div v-else-if="store.gridSections.length > 0" class="space-y-4">
        <section
          v-for="s in store.gridSections"
          :key="s.key"
          class="mb-4"
        >
          <header
            @click="store.toggleSectionCollapsed(s.key)"
            class="sticky top-[44px] z-20 flex items-center justify-between gap-2 px-3 py-2 rounded-xl bg-[#1C1C20]/95 backdrop-blur-md border border-white/[0.08] hover:border-white/[0.18] cursor-pointer transition-colors shadow-sm"
          >
            <div class="flex items-center gap-2 min-w-0">
              <ChevronRight
                class="w-4 h-4 text-[#8E8E93] transition-transform duration-150 shrink-0"
                :class="s.collapsed ? '' : 'rotate-90'"
              />
              <img
                v-if="s.kind === 'person' && s.avatarUrl"
                :src="s.avatarUrl"
                :alt="sectionTitle(s)"
                class="w-6 h-6 rounded-full object-cover ring-1 ring-white/20 shrink-0"
              />
              <Users v-else-if="s.kind === 'group_shot'" class="w-4 h-4 text-emerald-400 shrink-0" />
              <UserX v-else-if="s.kind === 'no_person'" class="w-4 h-4 text-[#8E8E93] shrink-0" />
              <User v-else-if="s.kind === 'person'" class="w-4 h-4 text-emerald-400 shrink-0" />
              <Layers
                v-else-if="s.kind === 'burst' || s.kind === 'subject' || s.kind === 'single'"
                class="w-4 h-4 text-purple-400 shrink-0"
              />
              <CalendarDays v-else class="w-4 h-4 text-sky-400 shrink-0" />

              <span class="text-xs font-semibold text-[#F4F4F5] truncate">
                {{ sectionTitle(s) }}
              </span>
              <span class="text-[11px] font-mono text-[#A1A1AA] bg-black/30 px-1.5 py-0.5 rounded shrink-0">
                {{ t.grid.photoCount.replace('{0}', s.memberIds.length.toString()) }}
              </span>
              <span
                v-if="s.pickedCount > 0"
                class="text-[10px] font-mono text-emerald-300 bg-emerald-500/15 border border-emerald-500/25 px-1.5 py-0.5 rounded shrink-0 inline-flex items-center gap-0.5"
              >
                <Check class="w-2.5 h-2.5 stroke-[3]" />
                <span>{{ s.pickedCount }}</span>
              </span>
              <span
                v-if="s.rejectedCount > 0"
                class="text-[10px] font-mono text-rose-300 bg-rose-500/15 border border-rose-500/25 px-1.5 py-0.5 rounded shrink-0 inline-flex items-center gap-0.5"
              >
                <X class="w-2.5 h-2.5 stroke-[3]" />
                <span>{{ s.rejectedCount }}</span>
              </span>
            </div>

            <div class="flex items-center gap-1.5 shrink-0" @click.stop>
              <button
                @click="store.setFlagForSection(s.key, 1)"
                class="px-2 py-0.5 rounded-lg bg-emerald-500/15 hover:bg-emerald-500/25 text-emerald-300 border border-emerald-500/30 text-[10px] font-medium cursor-pointer transition-all active:scale-95"
              >
                {{ t.grid.pickSection }}
              </button>
              <button
                @click="store.setFlagForSection(s.key, -1)"
                class="px-2 py-0.5 rounded-lg bg-rose-500/15 hover:bg-rose-500/25 text-rose-300 border border-rose-500/30 text-[10px] font-medium cursor-pointer transition-all active:scale-95"
              >
                {{ t.grid.rejectSection }}
              </button>
              <button
                v-if="s.memberIds.length > 1"
                @click="store.pickBestInSection(s.key)"
                class="px-2 py-0.5 rounded-lg bg-amber-400/20 hover:bg-amber-400/30 text-amber-300 border border-amber-400/35 text-[10px] font-semibold cursor-pointer transition-all active:scale-95"
              >
                {{ t.grid.pickBestRest }}
              </button>
            </div>
          </header>

          <div
            v-if="!s.collapsed && s.photos.length > 0"
            class="grid gap-4 mt-2.5 transition-all duration-150 ease-out"
            :style="{
              gridTemplateColumns: `repeat(auto-fill, minmax(${store.gridItemSize}px, 1fr))`,
            }"
          >
            <GridPhotoCard
              v-for="(photo, i) in s.photos"
              :key="photo.id"
              :photo="photo"
              :index="s.startIndex + i"
            />
          </div>
        </section>
      </div>

      <div
        v-if="store.gridGroupBy === 'none' ? store.filteredGroups.length === 0 : store.gridSections.length === 0"
        class="w-full h-full flex flex-col items-center justify-center gap-3 text-[#71717A] text-sm py-20"
      >
        <span>{{ t.grid.noPhotos }}</span>
        <button
          v-if="store.hasActiveFilters && store.groups.length > 0"
          @click="store.resetFilters()"
          class="px-4 py-1.5 rounded-full bg-[#0A84FF]/20 hover:bg-[#0A84FF]/30 text-[#64D2FF] border border-[#0A84FF]/35 text-xs font-medium cursor-pointer transition-all"
        >
          清除全部筛选条件 ({{ store.groups.length }} 张可用)
        </button>
      </div>
    </div>

    <!-- 多选批量操作悬浮胶囊条 (当选中 >= 2 张照片时出现) -->
    <div
      v-if="store.selectedIds.length > 1"
      class="mx-auto mb-2 px-4 py-1.5 rounded-full bg-[#1C1C1E]/90 backdrop-blur-2xl border border-white/[0.14] shadow-[0_12px_32px_rgba(0,0,0,0.5)] flex items-center space-x-3 text-xs z-20"
    >
      <span class="font-mono text-[#64D2FF] font-semibold">已选 {{ store.selectedIds.length }} 张</span>
      <div class="h-3.5 w-[1px] bg-white/15"></div>
      <button
        @click="store.batchSetFlag(1)"
        class="flex items-center space-x-1 px-2.5 py-0.5 rounded-full bg-[#30D158]/20 hover:bg-[#30D158]/30 text-[#30D158] font-medium cursor-pointer"
      >
        <Check class="w-3 h-3" />
        <span>批量留用</span>
      </button>
      <button
        @click="store.batchSetFlag(-1)"
        class="flex items-center space-x-1 px-2.5 py-0.5 rounded-full bg-[#FF453A]/20 hover:bg-[#FF453A]/30 text-[#FF6961] font-medium cursor-pointer"
      >
        <X class="w-3 h-3" />
        <span>批量淘汰</span>
      </button>
      <div class="flex items-center space-x-0.5">
        <button
          v-for="s in 5"
          :key="s"
          @click="store.batchSetRating(s)"
          class="p-0.5 text-[#FF9F0A] hover:scale-125 transition-transform cursor-pointer"
          :title="`批量设为 ${s} 星`"
        >
          <Star class="w-3.5 h-3.5 fill-current" />
        </button>
      </div>
      <button
        @click="store.clearMultiSelection()"
        class="text-[11px] text-[#8E8E93] hover:text-white underline cursor-pointer"
      >
        取消多选
      </button>
    </div>

    <!-- 底部网格控制与状态工具条 (36px) -->
    <div
      class="h-9 px-4 bg-[#16161A] border-t border-[#26262C] flex items-center justify-between text-xs text-[#8E8E98] flex-shrink-0 z-20 transition-colors"
    >
      <!-- 左侧统计 -->
      <div class="flex items-center space-x-3 font-mono text-[11px]">
        <span class="text-[#F4F4F5] font-semibold">{{ t.grid.totalPhotos.replace('{0}', store.filteredGroups.length.toString()) }}</span>
        <span class="text-white/20">|</span>
        <span class="text-[#A1A1AA]">{{ t.grid.selectedIndex.replace('{0}', (store.filteredGroups.length > 0 ? store.selectedIndex + 1 : 0).toString()) }}</span>
        <span v-if="store.compareIndex !== null" class="text-emerald-400 font-medium">
          {{ t.grid.compareTarget.replace('{0}', (store.compareIndex + 1).toString()) }}
        </span>
      </div>

      <!-- 中间操作提示 -->
      <div class="hidden md:flex items-center space-x-2 text-[11px] text-[#71717A] truncate px-2">
        <span class="truncate">{{ t.grid.hints }}</span>
      </div>

      <!-- 右侧网格缩放滑块与微调 -->
      <div class="flex items-center space-x-2">
        <button
          @click="store.setGridItemSize(store.gridItemSize - 20)"
          class="p-1 text-[#8E8E98] hover:text-white transition-colors cursor-pointer"
          title="缩小缩略图 [Ctrl + 滚轮向下]"
        >
          <ZoomOut class="w-3.5 h-3.5" />
        </button>

        <input
          type="range"
          min="110"
          max="480"
          step="10"
          :value="store.gridItemSize"
          @input="(e) => store.setGridItemSize(parseInt((e.target as HTMLInputElement).value, 10))"
          class="w-24 h-1 bg-[#26262C] rounded-lg appearance-none cursor-pointer accent-sky-400"
          title="调节缩略图尺寸"
        />

        <button
          @click="store.setGridItemSize(store.gridItemSize + 20)"
          class="p-1 text-[#8E8E98] hover:text-white transition-colors cursor-pointer"
          title="放大缩略图 [Ctrl + 滚轮向上]"
        >
          <ZoomIn class="w-3.5 h-3.5" />
        </button>

        <span class="font-mono text-[11px] text-[#A1A1AA] w-12 text-right">
          {{ store.gridItemSize }}px
        </span>

        <!-- 重置尺寸为 220px -->
        <button
          @click="store.setGridItemSize(220)"
          class="p-1 text-[#71717A] hover:text-[#F4F4F5] transition-colors cursor-pointer ml-1"
          :title="t.grid.resetGrid"
        >
          <RotateCcw class="w-3 h-3" />
        </button>
      </div>
    </div>
  </div>
</template>
