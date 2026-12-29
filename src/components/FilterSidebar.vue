<script setup lang="ts">
import { onMounted, ref, computed } from "vue";
import {
  HardDrive,
  Clock,
  Images,
  BookmarkCheck,
  Star,
  Trash2,
  CircleHelp,
  RefreshCw,
  Folder,
  Video,
  Search,
  ArrowUpDown,
  X,
  Server,
  Plus,
  Settings2,
  Sparkles,
  Loader2,
} from "lucide-vue-next";
import { usePhotoStore } from "../stores/photoStore";
import { useI18n } from "../i18n";
import type { ColorLabel } from "../types/photo";

const store = usePhotoStore();
const { t } = useI18n();
const showTrashConfirm = ref(false);
const isTrashing = ref(false);

const rejectedStats = computed(() => {
  const rejected = store.groups.filter((g) => g.flag === -1);
  let bytes = 0;
  let fileCount = 0;
  for (const g of rejected) {
    bytes += g.file_size_bytes || 0;
    if (g.std_image) fileCount += 1;
    if (g.raw_image) fileCount += 1;
    if (g.video_file) fileCount += 1;
    if (g.xmp_sidecar) fileCount += 1;
  }
  return {
    photos: rejected.length,
    files: fileCount,
    sizeMb: (bytes / (1024 * 1024)).toFixed(1),
  };
});

const handleConfirmTrashRejected = async () => {
  if (isTrashing.value) return;
  isTrashing.value = true;
  try {
    await store.trashRejectedPhotos();
    showTrashConfirm.value = false;
  } catch (err) {
    store.showToast(`移入回收站失败: ${String(err)}`);
  } finally {
    isTrashing.value = false;
  }
};

onMounted(async () => {
  await store.loadMountPoints();
  await store.loadNetworkDevices();
  await store.loadRecentWorkspaces();
});

const selectSmartCollection = (
  type: "all" | "best" | "picked" | "rejected" | "unflagged" | "five_star" | "videos"
) => {
  store.setSmartCollection(type);
};

const toggleColorLabel = (color: ColorLabel) => {
  store.toggleColorFilter(color);
};
</script>

<template>
  <aside
    class="w-60 flex-shrink-0 bg-[#18181A]/90 backdrop-blur-2xl border-r border-white/[0.08] flex flex-col justify-between text-xs select-none overflow-hidden transition-colors"
  >
    <!-- 上半区: 物理挂载磁盘与 SD 卡直达 -->
    <div class="flex-1 overflow-y-auto px-3 py-3.5 space-y-5">
      <!-- 全局搜索与多维排序 -->
      <div class="space-y-2">
        <div class="relative">
          <Search class="w-3.5 h-3.5 text-[#8E8E93] absolute left-2.5 top-1/2 -translate-y-1/2 pointer-events-none" />
          <input
            id="global-search-input"
            v-model="store.filter.search_query"
            type="text"
            placeholder="搜索文件名 / 标签 / 机身 [/]"
            class="w-full pl-8 pr-7 py-1.5 rounded-[10px] bg-black/30 border border-white/[0.08] text-[11px] text-[#F5F5F7] placeholder-[#636366] focus:outline-none focus:border-[#0A84FF]"
          />
          <button
            v-if="store.filter.search_query"
            @click="store.filter.search_query = ''"
            class="absolute right-2 top-1/2 -translate-y-1/2 text-[#8E8E93] hover:text-white cursor-pointer"
            title="清空搜索"
          >
            <X class="w-3 h-3" />
          </button>
        </div>

        <div class="flex items-center space-x-1.5">
          <select
            v-model="store.filter.sort_by"
            class="flex-1 px-2 py-1 rounded-lg bg-black/25 border border-white/[0.08] text-[11px] text-[#D1D1D6] focus:outline-none focus:border-[#0A84FF] cursor-pointer"
            title="排序依据"
          >
            <option value="name">按文件名</option>
            <option value="capture_time">按拍摄时间</option>
            <option value="rating">按星级评分</option>
            <option value="sharpness">按锐度评分</option>
            <option value="file_size">按文件大小</option>
          </select>
          <button
            @click="store.filter.sort_order = store.filter.sort_order === 'asc' ? 'desc' : 'asc'"
            class="px-2 py-1 rounded-lg bg-black/25 hover:bg-white/[0.08] border border-white/[0.08] text-[11px] text-[#D1D1D6] flex items-center space-x-1 cursor-pointer"
            :title="store.filter.sort_order === 'asc' ? '当前升序，点击切换降序' : '当前降序，点击切换升序'"
          >
            <ArrowUpDown class="w-3 h-3 text-[#0A84FF]" />
            <span class="font-mono text-[10px]">{{ store.filter.sort_order === 'asc' ? '升' : '降' }}</span>
          </button>
        </div>
        <!-- 一键清除筛选提示胶囊 -->
        <button
          v-if="store.hasActiveFilters"
          @click="store.resetFilters()"
          class="w-full flex items-center justify-between px-2.5 py-1.5 rounded-[9px] bg-[#0A84FF]/15 hover:bg-[#0A84FF]/25 border border-[#0A84FF]/30 text-[11px] text-[#64D2FF] font-medium cursor-pointer transition-all"
        >
          <span>当前已筛选 ({{ store.filteredGroups.length }} / {{ store.groups.length }})</span>
          <X class="w-3 h-3" />
        </button>
      </div>

      <div>
        <div class="flex items-center justify-between text-[11px] font-semibold text-[#8E8E93] px-1.5 mb-2">
          <span>{{ t.sidebar.storageDrives }}</span>
          <button
            @click="store.loadMountPoints"
            class="p-0.5 rounded hover:bg-white/[0.08] hover:text-[#F5F5F7] transition-colors cursor-pointer"
            title="刷新系统挂载设备"
          >
            <RefreshCw class="w-3 h-3 text-[#8E8E93] hover:text-[#F5F5F7]" />
          </button>
        </div>

        <div class="space-y-0.5">
          <button
            v-for="mount in store.mountPoints"
            :key="mount"
            @click="store.loadFolder(mount)"
            :class="[
              'w-full flex items-center space-x-2 px-2.5 py-1.5 rounded-[9px] transition-all text-left font-mono text-[11px] cursor-pointer',
              store.currentFolderPath.startsWith(mount)
                ? 'bg-white/[0.12] text-white shadow-[inset_0_1px_0_rgba(255,255,255,0.06)] font-semibold'
                : 'text-[#98989D] hover:bg-white/[0.06] hover:text-[#F5F5F7]',
            ]"
            :title="`打开存储卷: ${mount}`"
          >
            <HardDrive class="w-3.5 h-3.5 text-[#0A84FF] flex-shrink-0" />
            <span class="truncate font-medium">{{ mount }}</span>
          </button>
          <div v-if="store.mountPoints.length === 0" class="text-[10px] text-[#636366] italic px-2.5 py-1">
            未检测到可移动设备
          </div>
        </div>
      </div>

      <!-- 网络设备 / NAS -->
      <div>
        <div class="flex items-center justify-between text-[11px] font-semibold text-[#8E8E93] px-1.5 mb-2">
          <span>{{ t.sidebar.networkDevices }}</span>
          <div class="flex items-center space-x-1">
            <button
              @click="store.loadNetworkDevices()"
              class="p-0.5 rounded hover:bg-white/[0.08] hover:text-[#F5F5F7] transition-colors cursor-pointer"
              title="刷新网络设备列表"
            >
              <RefreshCw class="w-3 h-3 text-[#8E8E93] hover:text-[#F5F5F7]" />
            </button>
            <button
              @click="store.openNetworkModal(null)"
              class="p-0.5 rounded hover:bg-white/[0.08] hover:text-[#F5F5F7] transition-colors cursor-pointer"
              :title="t.network.addTitle"
            >
              <Plus class="w-3.5 h-3.5 text-[#30D158]" />
            </button>
          </div>
        </div>

        <div class="space-y-0.5">
          <div
            v-for="dev in store.networkDevices"
            :key="dev.id"
            class="group flex items-center space-x-1 rounded-[9px] transition-all"
            :class="store.currentFolderPath && dev.path && store.currentFolderPath.toLowerCase().startsWith(dev.path.toLowerCase())
              ? 'bg-white/[0.12] text-white'
              : 'text-[#98989D] hover:bg-white/[0.06] hover:text-[#F5F5F7]'"
          >
            <button
              @click="store.connectAndOpenNetworkDevice(dev)"
              class="flex-1 min-w-0 flex items-center space-x-2 px-2.5 py-1.5 text-left text-[11px] cursor-pointer"
              :title="dev.path"
            >
              <Server class="w-3.5 h-3.5 text-[#30D158] flex-shrink-0" />
              <span class="truncate font-medium">{{ dev.name }}</span>
            </button>
            <button
              @click.stop="store.openNetworkModal(dev)"
              class="opacity-0 group-hover:opacity-100 p-1 mr-1 rounded hover:bg-white/[0.12] text-[#8E8E93] hover:text-white transition-opacity cursor-pointer"
              :title="t.network.editTitle"
            >
              <Settings2 class="w-3 h-3" />
            </button>
          </div>

          <button
            v-if="store.networkDevices.length === 0"
            @click="store.openNetworkModal(null)"
            class="w-full flex items-center space-x-2 px-2.5 py-1.5 rounded-[9px] border border-dashed border-white/[0.1] text-[10px] text-[#8E8E93] hover:text-[#F5F5F7] hover:border-[#30D158]/40 transition-colors cursor-pointer"
          >
            <Server class="w-3 h-3 text-[#30D158]/80" />
            <span>{{ t.network.connectCta }}</span>
          </button>
        </div>
      </div>

      <!-- 智能分类集合 (Smart Collections) -->
      <div>
        <div class="text-[11px] font-semibold text-[#8E8E93] px-1.5 mb-2">
          {{ t.sidebar.smartCollections }}
        </div>
        <div class="space-y-0.5">
          <!-- 全部照片 -->
          <button
            @click="selectSmartCollection('all')"
            :class="[
              'w-full flex items-center justify-between px-2.5 py-1.5 rounded-[9px] transition-all cursor-pointer text-xs',
              store.filter.smart_collection === 'all'
                ? 'bg-white/[0.12] text-white font-semibold shadow-[inset_0_1px_0_rgba(255,255,255,0.06)]'
                : 'text-[#98989D] hover:bg-white/[0.06] hover:text-[#F5F5F7]',
            ]"
          >
            <div class="flex items-center space-x-2">
              <Images class="w-3.5 h-3.5 text-[#0A84FF]" />
              <span>{{ t.sidebar.allPhotos }}</span>
            </div>
            <span class="tabular-nums font-mono text-[10px] px-1.5 py-0.2 rounded-full bg-white/[0.07] text-[#98989D]">
              {{ store.smartCounts.all }}
            </span>
          </button>

          <!-- 视频媒体 Videos -->
          <button
            @click="selectSmartCollection('videos')"
            :class="[
              'w-full flex items-center justify-between px-2.5 py-1.5 rounded-[9px] transition-all cursor-pointer text-xs',
              store.filter.smart_collection === 'videos'
                ? 'bg-purple-500/20 text-purple-300 font-semibold shadow-[inset_0_1px_0_rgba(255,255,255,0.06)] ring-1 ring-purple-500/30'
                : 'text-[#98989D] hover:bg-white/[0.06] hover:text-[#F5F5F7]',
            ]"
          >
            <div class="flex items-center space-x-2">
              <Video class="w-3.5 h-3.5 text-purple-400" />
              <span>{{ t.sidebar.videos }}</span>
            </div>
            <span class="tabular-nums font-mono text-[10px] px-1.5 py-0.2 rounded-full bg-purple-500/15 text-purple-300 font-semibold">
              {{ store.smartCounts.videos }}
            </span>
          </button>

          <!-- 已留用 Picked -->
          <button
            @click="selectSmartCollection('picked')"
            :class="[
              'w-full flex items-center justify-between px-2.5 py-1.5 rounded-[9px] transition-all cursor-pointer text-xs',
              store.filter.smart_collection === 'picked'
                ? 'bg-[#30D158]/15 text-[#30D158] font-semibold shadow-[inset_0_1px_0_rgba(255,255,255,0.06)] ring-1 ring-[#30D158]/30'
                : 'text-[#98989D] hover:bg-white/[0.06] hover:text-[#F5F5F7]',
            ]"
          >
            <div class="flex items-center space-x-2">
              <BookmarkCheck class="w-3.5 h-3.5 text-[#30D158]" />
              <span>{{ t.sidebar.picked }}</span>
            </div>
            <span class="tabular-nums font-mono text-[10px] px-1.5 py-0.2 rounded-full bg-[#30D158]/15 text-[#30D158] font-semibold">
              {{ store.smartCounts.picked }}
            </span>
          </button>

          <!-- 最佳精选 Best Shots -->
          <button
            @click="selectSmartCollection('best')"
            :class="[
              'w-full flex items-center justify-between px-2.5 py-1.5 rounded-[9px] transition-all cursor-pointer text-xs',
              store.filter.smart_collection === 'best'
                ? 'bg-amber-400/20 text-amber-300 font-semibold shadow-[inset_0_1px_0_rgba(255,255,255,0.06)] ring-1 ring-amber-400/35'
                : 'text-[#98989D] hover:bg-white/[0.06] hover:text-[#F5F5F7]',
            ]"
          >
            <div class="flex items-center space-x-2">
              <Sparkles class="w-3.5 h-3.5 text-amber-400" />
              <span>{{ t.sidebar.bestShots }}</span>
            </div>
            <span class="tabular-nums font-mono text-[10px] px-1.5 py-0.2 rounded-full bg-amber-400/15 text-amber-300 font-semibold">
              {{ store.smartCounts.best }}
            </span>
          </button>

          <!-- 五星精选 5-Star -->
          <button
            @click="selectSmartCollection('five_star')"
            :class="[
              'w-full flex items-center justify-between px-2.5 py-1.5 rounded-[9px] transition-all cursor-pointer text-xs',
              store.filter.smart_collection === 'five_star'
                ? 'bg-amber-400/15 text-amber-300 font-semibold shadow-[inset_0_1px_0_rgba(255,255,255,0.06)] ring-1 ring-amber-400/30'
                : 'text-[#98989D] hover:bg-white/[0.06] hover:text-[#F5F5F7]',
            ]"
          >
            <div class="flex items-center space-x-2">
              <Star class="w-3.5 h-3.5 text-amber-400 fill-amber-400" />
              <span>{{ t.sidebar.fiveStar }}</span>
            </div>
            <span class="tabular-nums font-mono text-[10px] px-1.5 py-0.2 rounded-full bg-amber-400/15 text-amber-300 font-semibold">
              {{ store.smartCounts.five_star }}
            </span>
          </button>

          <!-- 待淘汰 Rejected -->
          <button
            @click="selectSmartCollection('rejected')"
            :class="[
              'w-full flex items-center justify-between px-2.5 py-1.5 rounded-[9px] transition-all cursor-pointer text-xs',
              store.filter.smart_collection === 'rejected'
                ? 'bg-[#FF453A]/15 text-[#FF6961] font-semibold shadow-[inset_0_1px_0_rgba(255,255,255,0.06)] ring-1 ring-[#FF453A]/30'
                : 'text-[#98989D] hover:bg-white/[0.06] hover:text-[#F5F5F7]',
            ]"
          >
            <div class="flex items-center space-x-2">
              <Trash2 class="w-3.5 h-3.5 text-[#FF453A]" />
              <span>{{ t.sidebar.rejected }}</span>
            </div>
            <span class="tabular-nums font-mono text-[10px] px-1.5 py-0.2 rounded-full bg-[#FF453A]/15 text-[#FF6961] font-semibold">
              {{ store.smartCounts.rejected }}
            </span>
          </button>

          <!-- 未标记 Unflagged -->
          <button
            @click="selectSmartCollection('unflagged')"
            :class="[
              'w-full flex items-center justify-between px-2.5 py-1.5 rounded-[9px] transition-all cursor-pointer text-xs',
              store.filter.smart_collection === 'unflagged'
                ? 'bg-white/[0.12] text-white font-semibold shadow-[inset_0_1px_0_rgba(255,255,255,0.06)]'
                : 'text-[#98989D] hover:bg-white/[0.06] hover:text-[#F5F5F7]',
            ]"
          >
            <div class="flex items-center space-x-2">
              <CircleHelp class="w-3.5 h-3.5 text-[#8E8E93]" />
              <span>{{ t.sidebar.unflagged }}</span>
            </div>
            <span class="tabular-nums font-mono text-[10px] px-1.5 py-0.2 rounded-full bg-white/[0.07] text-[#98989D]">
              {{ store.smartCounts.unflagged }}
            </span>
          </button>

          <!-- 一键筛出所有最佳照片 -->
          <button
            v-if="store.groups.length > 0"
            @click="store.selectAllBestPhotos()"
            :disabled="store.isPickingAllBest"
            class="mt-1.5 w-full flex items-center justify-center space-x-1.5 px-2.5 py-1.5 rounded-lg bg-amber-400/15 hover:bg-amber-400/25 text-amber-300 border border-amber-400/35 text-[11px] font-semibold transition-all cursor-pointer disabled:opacity-50"
            :title="t.grid.pickAllBestTip"
          >
            <Loader2 v-if="store.isPickingAllBest" class="w-3.5 h-3.5 animate-spin" />
            <Sparkles v-else class="w-3.5 h-3.5" />
            <span>{{ store.isPickingAllBest ? t.grid.pickingAllBest : t.grid.pickAllBest }}</span>
          </button>
        </div>
      </div>

      <!-- 色彩标签选择器 (Color Labels) -->
      <div>
        <div class="text-[11px] font-semibold text-[#8E8E93] px-1.5 mb-2">
          {{ t.sidebar.colorLabels }}
        </div>
        <div class="flex items-center justify-between px-2.5 py-2 bg-black/25 rounded-[10px] border border-white/[0.08]">
          <button
            v-for="color in (['red', 'yellow', 'green', 'blue', 'purple'] as ColorLabel[])"
            :key="color"
            @click="toggleColorLabel(color)"
            :class="[
              'w-5 h-5 rounded-full flex items-center justify-center transition-all cursor-pointer shadow-sm',
              store.filter.colors.includes(color)
                ? 'scale-115 ring-2 ring-white/70 shadow-md'
                : 'opacity-70 hover:opacity-100 hover:scale-105',
              color === 'red' ? 'bg-[#EF4444]' : '',
              color === 'yellow' ? 'bg-[#F59E0B]' : '',
              color === 'green' ? 'bg-[#10B981]' : '',
              color === 'blue' ? 'bg-[#3B82F6]' : '',
              color === 'purple' ? 'bg-[#8B5CF6]' : '',
            ]"
            :title="`${t.sidebar.colorLabels}: ${color}`"
          />
        </div>
      </div>

      <!-- 最近访问目录 -->
      <div v-if="store.recentWorkspaces.length > 0">
        <div class="text-[11px] font-semibold text-[#8E8E93] px-1.5 mb-2 flex items-center space-x-1.5">
          <Clock class="w-3 h-3 text-[#8E8E93]" />
          <span>{{ t.sidebar.recentWorkspaces }}</span>
        </div>
        <div class="space-y-1">
          <button
            v-for="ws in store.recentWorkspaces.slice(0, 5)"
            :key="ws.id"
            @click="store.loadFolder(ws.folder_path)"
            :class="[
              'w-full flex items-center space-x-1.5 px-2.5 py-1.5 rounded-lg text-left transition-all truncate cursor-pointer text-[11px]',
              store.currentFolderPath === ws.folder_path
                ? 'bg-[#22222A] text-white border border-[#2E2E38] shadow-sm font-medium'
                : 'text-[#8E8E98] hover:bg-[#1C1C22] hover:text-[#F4F4F5] border border-transparent',
            ]"
            :title="ws.folder_path"
          >
            <Folder class="w-3 h-3 flex-shrink-0 text-amber-500/80" />
            <span class="truncate font-mono">{{ ws.folder_path }}</span>
          </button>
        </div>
      </div>
    </div>

    <!-- 底部安全清理入口: 将已淘汰废片移入系统回收站 -->
    <div v-if="store.smartCounts.rejected > 0" class="p-3 border-t border-white/[0.06]">
      <button
        @click="showTrashConfirm = true"
        class="w-full flex items-center justify-center space-x-1.5 px-3 py-2 rounded-xl bg-[#FF453A]/15 hover:bg-[#FF453A]/25 text-[#FF6961] border border-[#FF453A]/30 text-[11px] font-semibold transition-all cursor-pointer"
      >
        <Trash2 class="w-3.5 h-3.5" />
        <span>清理淘汰废片 ({{ store.smartCounts.rejected }})</span>
      </button>
    </div>

    <!-- 回收站清理二次确认弹窗 -->
    <div
      v-if="showTrashConfirm"
      class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/65 backdrop-blur-md"
      @click.self="showTrashConfirm = false"
    >
      <div class="w-full max-w-sm rounded-2xl bg-[#1C1C1E] border border-white/[0.12] p-5 space-y-4 shadow-2xl text-[#F5F5F7]">
        <div class="flex items-center space-x-2 text-[#FF453A]">
          <Trash2 class="w-5 h-5" />
          <h3 class="text-sm font-semibold">移入系统回收站确认</h3>
        </div>
        <p class="text-xs text-[#AEAEB2] leading-relaxed">
          将把 <span class="text-white font-semibold">{{ rejectedStats.photos }}</span> 组已淘汰资产（共
          <span class="text-white font-semibold">{{ rejectedStats.files }}</span> 个关联 JPG / RAW / XMP 文件，约
          <span class="text-white font-semibold">{{ rejectedStats.sizeMb }} MB</span>）安全移入系统回收站（可从回收站还原）。
        </p>
        <div class="flex items-center justify-end space-x-2">
          <button
            @click="showTrashConfirm = false"
            class="px-3.5 py-1.5 rounded-full text-xs bg-white/[0.08] hover:bg-white/[0.14] text-[#F5F5F7] cursor-pointer"
          >
            取消
          </button>
          <button
            @click="handleConfirmTrashRejected"
            :disabled="isTrashing"
            class="px-4 py-1.5 rounded-full text-xs font-semibold bg-[#FF453A] hover:bg-[#FF3B30] text-white cursor-pointer disabled:opacity-50"
          >
            {{ isTrashing ? '清理中...' : '确认移入回收站' }}
          </button>
        </div>
      </div>
    </div>
  </aside>
</template>
