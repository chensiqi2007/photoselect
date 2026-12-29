<script setup lang="ts">
import { Check, X, Star, Layers, Play } from "lucide-vue-next";
import { usePhotoStore } from "../../stores/photoStore";
import { useI18n } from "../../i18n";
import type { PhotoGroup } from "../../types/photo";

const props = defineProps<{
  photo: PhotoGroup;
  index: number;
}>();

const store = usePhotoStore();
const { t } = useI18n();

const getBadgeLabel = (photo: PhotoGroup): string => {
  if (photo.video_file) return "VIDEO";
  if (photo.std_image && photo.raw_image) return "RAW+JPG";
  if (photo.raw_image) return "RAW";
  return "JPG";
};

// 单击照片卡片 (支持 Shift 区间连选与 Ctrl 增减多选)
const handleCardClick = (e: MouseEvent) => {
  const isCtrl = e.ctrlKey || e.metaKey;
  if (e.shiftKey || isCtrl) {
    store.selectPhotoWithModifiers(props.index, { ctrlKey: isCtrl, shiftKey: e.shiftKey });
  } else {
    store.selectPhotoWithModifiers(props.index, {});
  }
};

const handleDoubleClick = () => {
  store.selectIndex(props.index, false);
  store.viewMode = "loupe";
};

const colorClassMap: Record<string, string> = {
  red: "border-b-4 border-b-[#EF4444]",
  yellow: "border-b-4 border-b-[#F59E0B]",
  green: "border-b-4 border-b-[#10B981]",
  blue: "border-b-4 border-b-[#3B82F6]",
  purple: "border-b-4 border-b-[#8B5CF6]",
  none: "border-b-4 border-b-transparent",
};

const isStackedCollapsed = (photo: PhotoGroup) => {
  if (!store.isGroupFoldedMode) return false;
  const gid = photo.burst_group_id || photo.subject_group_id;
  if (!gid) return false;
  const info = store.groupInfoMap.get(gid);
  return info && info.count > 1 && !info.isExpanded;
};

const getGroupSummary = (photo: PhotoGroup) => {
  const gid = photo.burst_group_id || photo.subject_group_id;
  if (!gid) return null;
  const info = store.groupInfoMap.get(gid);
  if (!info || info.count <= 1) return null;
  return {
    gid,
    count: info.count,
    isExpanded: info.isExpanded,
  };
};
</script>

<template>
  <div
    :data-grid-index="index"
    @click="handleCardClick"
    @dblclick="handleDoubleClick"
    :class="[
      'group relative w-full aspect-[4/3] scroll-mt-[100px] rounded-2xl bg-[#1C1C1E] cursor-pointer overflow-hidden transition-all duration-200 ease-out flex flex-col justify-between border shadow-sm',
      // 折叠叠放视觉层次阴影
      isStackedCollapsed(photo)
        ? 'shadow-[4px_4px_0px_#2C2C2E,8px_8px_0px_#1C1C1E] ring-1 ring-[#BF5AF2]/70'
        : '',
      // 选定高亮逻辑 (Apple Blue + 多选状态)
      index === store.selectedIndex
        ? 'border-[#0A84FF] ring-2 ring-[#0A84FF] shadow-[0_0_24px_rgba(10,132,255,0.35)] scale-[1.015] z-10'
        : store.selectedIds.includes(photo.id)
        ? 'border-[#64D2FF] ring-2 ring-[#64D2FF]/80 shadow-[0_0_16px_rgba(100,210,255,0.28)] z-10'
        : index === store.compareIndex
        ? 'border-[#30D158] ring-2 ring-[#30D158] shadow-[0_0_24px_rgba(48,209,88,0.35)] scale-[1.015] z-10'
        : 'border-white/[0.08] hover:border-white/[0.22] hover:-translate-y-0.5 hover:shadow-xl opacity-90 hover:opacity-100',
      colorClassMap[photo.color_label] || '',
    ]"
  >
    <!-- 淘汰半透明遮罩 -->
    <div
      v-if="photo.flag === -1"
      class="absolute inset-0 bg-black/65 z-10 flex items-center justify-center pointer-events-none backdrop-blur-[0.5px]"
    >
      <div class="w-9 h-9 rounded-full bg-rose-500/90 flex items-center justify-center text-white shadow-xl">
        <X class="w-5 h-5 stroke-[3]" />
      </div>
    </div>

    <!-- 视频优先展示首帧，照片展示轻量缩略图流 -->
    <video
      v-if="photo.video_file"
      :src="store.getPreviewUrl(photo) + '#t=0.01'"
      preload="metadata"
      muted
      playsinline
      class="absolute inset-0 w-full h-full object-cover select-none pointer-events-none transition-transform duration-200 group-hover:scale-[1.02]"
    ></video>
    <img
      v-else
      :src="store.getThumbnailUrl(photo)"
      loading="lazy"
      decoding="async"
      alt=""
      class="absolute inset-0 w-full h-full object-cover select-none pointer-events-none transition-transform duration-200 group-hover:scale-[1.02]"
    />

    <!-- 视频文件中央播放器微标 -->
    <div v-if="photo.video_file" class="absolute inset-0 flex items-center justify-center pointer-events-none z-10">
      <div class="w-10 h-10 rounded-full bg-black/60 backdrop-blur-xs border border-white/20 flex items-center justify-center text-white/90 shadow-lg group-hover:scale-110 group-hover:bg-purple-600/80 transition-all">
        <Play class="w-5 h-5 ml-0.5 fill-white/90" />
      </div>
    </div>

    <!-- 卡片顶部悬浮条: 编号 + 留用徽章 + 对比身份徽章 + 叠放操作 -->
    <div class="relative z-20 p-2 flex items-center justify-between bg-gradient-to-b from-black/80 via-black/40 to-transparent">
      <div class="flex items-center space-x-1">
        <span class="text-[10px] font-mono font-bold text-white/90 bg-black/70 px-1.5 py-0.5 rounded backdrop-blur-sm shadow-sm">
          #{{ index + 1 }}
        </span>

        <!-- 对比角色徽章 -->
        <span
          v-if="index === store.selectedIndex && (store.viewMode === 'compare' || store.compareIndex !== null)"
          class="text-[9px] font-mono font-bold px-1.5 py-0.2 rounded bg-blue-600 text-white shadow-sm"
        >
          {{ t.grid.refBadge }}
        </span>
        <span
          v-else-if="index === store.compareIndex"
          class="text-[9px] font-mono font-bold px-1.5 py-0.2 rounded bg-emerald-600 text-white shadow-sm"
        >
          {{ t.grid.candBadge }}
        </span>

        <!-- 连拍/同主体动作与最佳代表帧徽章 -->
        <span
          v-if="photo.burst_group_id || photo.subject_group_id"
          :class="[
            'text-[9px] font-mono font-bold px-1.5 py-0.2 rounded flex items-center space-x-0.5 shadow-sm',
            (photo.is_burst_best || photo.is_subject_best) ? 'bg-amber-400 text-black font-extrabold' : 'bg-purple-600/95 text-white'
          ]"
          :title="(photo.is_burst_best || photo.is_subject_best) ? '推荐最佳代表帧 (Best Shot)' : `分组 ${photo.burst_group_id || photo.subject_group_id}`"
        >
          <span>{{ (photo.is_burst_best || photo.is_subject_best) ? '★ BEST' : (photo.burst_group_id ? 'BURST' : 'SUBJ') }}</span>
        </span>

        <!-- 严格重复帧警示 -->
        <span
          v-if="photo.is_duplicate"
          class="text-[9px] font-mono font-bold px-1.5 py-0.2 rounded bg-rose-600/90 text-white shadow-sm"
          title="与前帧内容极度雷同/重复"
        >
          DUP
        </span>
      </div>

      <!-- 右侧操作栏: 折叠展开控件 + 留优汰次 + 留用旗标 -->
      <div class="flex items-center space-x-1">
        <!-- 折叠展开按钮 -->
        <button
          v-if="getGroupSummary(photo)"
          @click.stop="store.toggleGroupExpanded(getGroupSummary(photo)!.gid)"
          :class="[
            'text-[9px] font-mono font-bold px-2 py-0.5 rounded shadow-sm flex items-center space-x-1 cursor-pointer transition-all active:scale-95',
            getGroupSummary(photo)!.isExpanded
              ? 'bg-[#222228]/90 hover:bg-[#32323A] text-purple-300 border border-purple-500/40'
              : 'bg-purple-600 hover:bg-purple-500 text-white'
          ]"
          :title="getGroupSummary(photo)!.isExpanded ? '点击折叠此组' : `该组共叠放 ${getGroupSummary(photo)!.count} 张，点击展开`"
        >
          <Layers class="w-2.5 h-2.5" />
          <span>{{ getGroupSummary(photo)!.isExpanded ? '折叠' : `${getGroupSummary(photo)!.count}张` }}</span>
        </button>

        <!-- 留优汰次一键高能动作 (仅折叠状态或组代表帧展示) -->
        <button
          v-if="getGroupSummary(photo) && !getGroupSummary(photo)!.isExpanded"
          @click.stop="store.pickBestAndRejectRest(getGroupSummary(photo)!.gid)"
          class="text-[9px] font-mono font-bold px-2 py-0.5 rounded bg-amber-400 hover:bg-amber-300 text-black shadow-sm cursor-pointer transition-all active:scale-95"
          :title="`一键选优：保留最佳帧(Pick)，其余 ${getGroupSummary(photo)!.count - 1} 张全部淘汰(Reject)`"
        >
          ★ 留优汰次
        </button>

        <!-- 留用标记 -->
        <div v-if="photo.flag === 1" class="bg-emerald-500 text-white rounded p-0.5 shadow-md">
          <Check class="w-3 h-3 stroke-[3]" />
        </div>
      </div>
    </div>

    <!-- 卡片底部文件名与参数 -->
    <div class="relative z-20 p-2 flex items-center justify-between gap-1 bg-gradient-to-t from-black/85 via-black/45 to-transparent">
      <div class="truncate text-[11px] font-mono text-white/95 font-medium max-w-[56%] flex items-center space-x-1">
        <span class="truncate">{{ photo.base_name }}</span>
        <span
          v-if="photo.tags && photo.tags.length > 0"
          class="text-[9px] text-sky-300 bg-sky-500/20 px-1 rounded font-normal shrink-0 border border-sky-500/30"
          :title="photo.tags.join(', ')"
        >
          {{ photo.tags.length }}
        </span>
      </div>

      <div class="flex items-center space-x-1">
        <!-- 鼠标悬停快速留用/淘汰按钮 -->
        <div class="hidden group-hover:flex items-center space-x-1 mr-0.5">
          <button
            @click.stop="store.setFlagForPhoto(photo, photo.flag === 1 ? 0 : 1)"
            class="p-1 rounded-md backdrop-blur-sm border transition-all cursor-pointer active:scale-90"
            :class="photo.flag === 1
              ? 'bg-[#30D158] border-[#30D158] text-white'
              : 'bg-black/60 border-white/15 text-white/85 hover:bg-[#30D158]/90 hover:border-[#30D158]'"
            title="留用 / 取消留用 [P]"
          >
            <Check class="w-2.5 h-2.5 stroke-[3]" />
          </button>
          <button
            @click.stop="store.setFlagForPhoto(photo, photo.flag === -1 ? 0 : -1)"
            class="p-1 rounded-md backdrop-blur-sm border transition-all cursor-pointer active:scale-90"
            :class="photo.flag === -1
              ? 'bg-[#FF453A] border-[#FF453A] text-white'
              : 'bg-black/60 border-white/15 text-white/85 hover:bg-[#FF453A]/90 hover:border-[#FF453A]'"
            title="淘汰 / 取消淘汰 [X]"
          >
            <X class="w-2.5 h-2.5 stroke-[3]" />
          </button>
        </div>

        <span
          :class="[
            'text-[9px] font-mono font-bold px-1.5 py-0.2 rounded border',
            photo.video_file
              ? 'bg-purple-600/90 text-white border-purple-400/40'
              : 'bg-black/60 text-white/90 border-white/10'
          ]"
        >
          {{ getBadgeLabel(photo) }}
        </span>
        <div v-if="photo.rating > 0" class="flex items-center space-x-0.5">
          <Star
            v-for="s in photo.rating"
            :key="s"
            class="w-2.5 h-2.5 text-amber-400 fill-amber-400"
          />
        </div>
      </div>
    </div>
  </div>
</template>
