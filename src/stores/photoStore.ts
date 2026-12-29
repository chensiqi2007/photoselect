import { defineStore } from "pinia";
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import type {
  ColorLabel,
  FilterState,
  FlagStatus,
  PhotoGroup,
  ScanResult,
  ViewMode,
  GridGroupBy,
  GridSection,
  GridSectionKind,
  WorkspaceRecord,
  BurstConfig,
  BurstCluster,
  SimilarityConfig,
  SubjectCluster,
  PersonCluster,
  ComputeBackendMode,
  ComputeCapabilities,
  InferenceTelemetry,
  TrashSummary,
  NetworkDevice,
  SaveNetworkDeviceInput,
  DiscoveredNas,
  LocalSubnetInfo,
  NetworkShareInfo,
  NetworkConnectionResult,
} from "../types/photo";
import type { DetectedFace, DetectedEye } from "../types/eye";
import { detectEyesInImage, clearEyeDetectionCache } from "../utils/eyeDetector";
import pkg from "../../package.json";

export const APP_VERSION: string = pkg.version || "1.5.0";

export interface AiSelectionSettings {
  enabled: boolean;
  baseUrl: string;
  model: string;
  hasApiKey: boolean;
  dualModelFusion: boolean;
  isLocalEndpoint: boolean;
  vramProfile: string;
  recommendedVramProfile: string;
  detectedVramMb: number;
  eyeModelTier: "fast" | "enhanced";
  eyeProAvailable: boolean;
}

export interface EnhancedModelPreset {
  id: string;
  name: string;
  family: string;
  sizeLabel: string;
  minVramGb: number;
  license: string;
  recommended: boolean;
  description: string;
  specializedId: string;
  installed: boolean;
  specializedInstalled: boolean;
  installedSizeBytes: number;
}

export interface LocalVlmModelInfo {
  name: string;
  sizeBytes: number;
}

export interface LocalVlmStatus {
  ollamaRunning: boolean;
  ollamaBinaryFound: boolean;
  ollamaSource: "running_external" | "bundled" | "managed" | "system" | "none" | string;
  ollamaPath: string | null;
  ollamaManagedDir: string;
  endpoint: string;
  detectedVramMb: number;
  recommendedVramProfile: string;
  installedModels: LocalVlmModelInfo[];
  presets: EnhancedModelPreset[];
  error: string | null;
}

export interface OllamaInstallProgress {
  status: string;
  completed: number;
  total: number;
  percent: number;
  done: boolean;
  error: string | null;
}

export interface EnhancedModelProgress {
  model: string;
  status: string;
  completed: number;
  total: number;
  percent: number;
  done: boolean;
  error: string | null;
}

export interface AiPhotoResult {
  id: string;
  score: number;
  recommendation: "pick" | "review" | "reject";
  reasons: string[];
  suggestedRating: number;
  suggestedFlag: FlagStatus;
  selected: boolean;
  applyRating: boolean;
  applyFlag: boolean;
}

export interface AiBatchProgress {
  completed: number;
  total: number;
  batch: number;
  batches: number;
  results: Omit<AiPhotoResult, "selected" | "applyRating" | "applyFlag">[];
  error: string | null;
  finished: boolean;
}

let detectEyesTimer: ReturnType<typeof setTimeout> | null = null;
let detectRequestId = 0;

function readInitialGridGroupBy(): GridGroupBy {
  if (typeof localStorage === "undefined") return "none";
  const raw = localStorage.getItem("photoselect_grid_group_by");
  if (raw === "person" || raw === "cluster" || raw === "date" || raw === "none") {
    return raw;
  }
  return "none";
}

function sectionStorageKey(groupBy: GridGroupBy, folderPath: string): string {
  return `photoselect_sections::${groupBy}::${folderPath}`;
}

function sectionMetaOf(
  photo: PhotoGroup,
  groupBy: GridGroupBy,
  personAliases: Record<string, string>
): { key: string; kind: GridSectionKind; label: string; personId?: string; clusterId?: string } {
  if (groupBy === "person") {
    const pids = photo.person_group_ids || [];
    if (pids.length === 0) {
      return { key: "person:__none", kind: "no_person", label: "" };
    }
    if (pids.length > 1) {
      return { key: "person:__group", kind: "group_shot", label: "" };
    }
    const pid = pids[0];
    const alias = (personAliases[pid] || "").trim();
    return { key: `person:${pid}`, kind: "person", label: alias || pid, personId: pid };
  }

  if (groupBy === "cluster") {
    const gid = photo.burst_group_id || photo.subject_group_id;
    if (!gid) {
      return { key: "cluster:__single", kind: "single", label: "" };
    }
    const kind: GridSectionKind = photo.burst_group_id ? "burst" : "subject";
    return { key: `cluster:${gid}`, kind, label: gid, clusterId: gid };
  }

  const rawDate = (photo.capture_time || photo.exif?.capture_time || "")
    .trim()
    .slice(0, 10)
    .replace(/:/g, "-");
  if (/^\d{4}-\d{2}-\d{2}$/.test(rawDate)) {
    return { key: `date:${rawDate}`, kind: "date", label: rawDate };
  }
  return { key: "date:__unknown", kind: "unknown_date", label: "" };
}

export const usePhotoStore = defineStore("photo", {
  state: () => ({
    currentFolderPath: "" as string,
    groups: [] as PhotoGroup[],
    selectedIndex: 0 as number,
    isScanning: false as boolean,
    mountPoints: [] as string[],
    recentWorkspaces: [] as WorkspaceRecord[],
    scanError: null as string | null,

    // 本地网络设备 / NAS 管理
    networkDevices: [] as NetworkDevice[],
    discoveredNas: [] as DiscoveredNas[],
    isDiscoveringNas: false as boolean,
    networkModalOpen: false as boolean,
    editingNetworkDevice: null as NetworkDevice | null,

    // 视图模式与显示配置
    viewMode: "loupe" as ViewMode, // loupe | grid | compare
    autoAdvance: true as boolean, // 打星/打标后自动推进到下一张
    rawPreviewMode: (typeof localStorage !== "undefined" && localStorage.getItem("photoselect_raw_preview_mode") === "true") as boolean,
    focusPeaking: false as boolean, // WebGL 峰值对焦开关 [F]
    viewportBg: (typeof localStorage !== "undefined" && localStorage.getItem("photoselect_viewport_bg")) || "#1E1E1E", // #1E1E1E (18%标准中性灰), #000000, #FFFFFF

    // 对比模式与网格配置
    compareIndex: null as number | null, // 第二张对比图的索引 (通过 Ctrl+点击 选择)
    syncCompareZoom: true as boolean, // 对比模式下双图是否联动缩放和平移
    gridItemSize: (typeof localStorage !== "undefined" && parseInt(localStorage.getItem("photoselect_grid_size") || "220", 10)) || 220, // 网格卡片基准尺寸(px)

    // 多选批量操作与撤销栈 / 预览旋转 / 外部联动
    selectedIds: [] as string[],
    lastAnchorIndex: null as number | null,
    undoStack: [] as { label: string; items: { id: string; before: { flag: FlagStatus; rating: number; color_label: ColorLabel }; after: { flag: FlagStatus; rating: number; color_label: ColorLabel } }[] }[],
    redoStack: [] as { label: string; items: { id: string; before: { flag: FlagStatus; rating: number; color_label: ColorLabel }; after: { flag: FlagStatus; rating: number; color_label: ColorLabel } }[] }[],
    toastMessage: "" as string,
    rotationMap: {} as Record<string, number>,
    personAliases: {} as Record<string, string>,
    externalEditorPath: null as string | null,

    // 交叉过滤器状态
    filter: {
      min_rating: 0,
      flags: [] as FlagStatus[],
      colors: [] as ColorLabel[],
      raw_plus_jpg_only: false,
      search_query: "",
      sort_by: "name",
      sort_order: "asc",
      smart_collection: "all",
    } as FilterState,

    // 界面侧边栏与抽屉
    sidebarCollapsed: false as boolean,
    exportDrawerOpen: false as boolean,
    settingsModalOpen: false as boolean,
    settingsScrollSection: "" as string,
    onboardingOpen: false as boolean,
    onboardingStep: 0 as number,
    whatsNewOpen: false as boolean,
    whatsNewPreviousVersion: "" as string,
    appVersion: APP_VERSION as string,
    aiSelectionPanelOpen: false as boolean,
    aiSettings: null as AiSelectionSettings | null,
    localVlmStatus: null as LocalVlmStatus | null,
    ollamaStarting: false as boolean,
    ollamaInstalling: false as boolean,
    ollamaInstallProgress: null as OllamaInstallProgress | null,
    enhancedModelDownloading: "" as string,
    enhancedModelProgress: null as EnhancedModelProgress | null,
    aiSelectionBusy: false as boolean,
    aiSelectionProgress: { completed: 0, total: 0, batch: 0, batches: 0 },
    aiSelectionResults: [] as AiPhotoResult[],
    aiSelectionError: "" as string,

    // 系统外观模式 (dark / light)
    theme: (typeof localStorage !== "undefined" && (localStorage.getItem("photoselect_theme") as "dark" | "light")) || "dark",

    // 页面与字体缩放级别 (100% / 125% / 150% / 200%)
    uiScale: (typeof localStorage !== "undefined" && parseInt(localStorage.getItem("photoselect_ui_scale") || "100", 10)) || 100,

    // 智能人眼对焦与人脸识别检测 (Narrative Select 级 Eye AF 引擎)
    eyeAfEnabled: (typeof localStorage !== "undefined" && localStorage.getItem("photoselect_eye_af") !== "false"), // 是否开启人眼识别
    eyePanelOpen: (typeof localStorage !== "undefined" && localStorage.getItem("photoselect_eye_panel") !== "false"), // 是否展开人眼特写检视面板
    currentFaces: [] as DetectedFace[], // 当前照片识别到的人脸与双眼实体
    isDetectingEyes: false as boolean,
    eyeDetectionFailed: false as boolean,
    targetLockOnEye: null as { x: number; y: number } | null, // 智能吸附定位目标

    // 毫秒级高速连拍聚合实体状态
    burstClusters: [] as BurstCluster[],
    isBurstClustering: false as boolean,
    isPickingAllBest: false as boolean,

    // 严格去重与同主体视觉聚类状态
    subjectClusters: [] as SubjectCluster[],
    isAnalyzingSimilarity: false as boolean,

    // 人物识别聚类状态 (YuNet + SFace)
    personClusters: [] as PersonCluster[],
    isClusteringPersons: false as boolean,

    // NPU / GPU / CPU 神经算力驱动状态与性能遥测
    computeCapabilities: null as ComputeCapabilities | null,
    selectedComputeBackend: ((typeof localStorage !== "undefined" && localStorage.getItem("photoselect_compute_backend")) || "auto") as ComputeBackendMode,
    lastInferenceTelemetry: null as InferenceTelemetry | null,
    autoTagScene: (typeof localStorage !== "undefined" && localStorage.getItem("photoselect_auto_tag_scene") === "true") as boolean,

    // 分组折叠选片视图 (Group Stacking / Folding View)
    isGroupFoldedMode: (typeof localStorage !== "undefined" && localStorage.getItem("photoselect_group_folded") === "true") as boolean,
    expandedGroupIds: [] as string[],

    // 网格分区显示与折叠聚类组状态
    gridGroupBy: readInitialGridGroupBy() as GridGroupBy,
    collapsedSectionKeys: [] as string[],
  }),

  getters: {
    /// 筛选并排序后的基础照片列表
    sortedFilteredGroups(state): PhotoGroup[] {
      const baseFiltered = state.groups.filter((g) => {
        // 1. 最低星级过滤
        if (g.rating < state.filter.min_rating) return false;

        // 2. 旗标过滤 (Pick / Reject / Unflagged)
        if (state.filter.flags.length > 0 && !state.filter.flags.includes(g.flag)) {
          return false;
        }

        // 3. 色标分类过滤 (红/黄/绿/蓝/紫)
        if (state.filter.colors.length > 0 && !state.filter.colors.includes(g.color_label)) {
          return false;
        }

        // 4. 仅看 RAW+JPG 智能同名绑定照片
        if (state.filter.raw_plus_jpg_only && (!g.raw_image || !g.std_image)) {
          return false;
        }

        // 4.1 仅看视频 / 仅看照片
        if (state.filter.video_only && !g.video_file) {
          return false;
        }
        if (state.filter.photo_only && g.video_file) {
          return false;
        }

        // 4.5 人物聚类筛选
        if (state.filter.selected_person_id) {
          const personIds = g.person_group_ids || [];
          if (!personIds.includes(state.filter.selected_person_id)) {
            return false;
          }
        }

        // 4.6 全局关键词搜索 (文件名 / 标签 / 机身 / 镜头 / 场景 / 人物别名)
        const q = (state.filter.search_query || "").trim().toLowerCase();
        if (q) {
          const personNames = (g.person_group_ids || [])
            .map((pid) => `${pid} ${state.personAliases[pid] || ""}`)
            .join(" ");
          const haystack = [
            g.base_name,
            ...(g.tags || []),
            g.exif?.camera_model || "",
            g.exif?.lens_model || "",
            g.scene_tag || "",
            personNames,
          ]
            .join(" ")
            .toLowerCase();
          if (!haystack.includes(q)) {
            return false;
          }
        }

        // 5. 智能分类视图快速筛选
        switch (state.filter.smart_collection) {
          case "best":
            return !!(g.is_burst_best || g.is_subject_best);
          case "picked":
            return g.flag === 1;
          case "rejected":
            return g.flag === -1;
          case "unflagged":
            return g.flag === 0;
          case "five_star":
            return g.rating === 5;
          case "videos":
            return !!g.video_file;
          default:
            return true;
        }
      });

      // 多维排序 (当用户切换为非默认文件名升序或指定降序时生效)
      const sortBy = state.filter.sort_by || "name";
      const sortOrder = state.filter.sort_order || "asc";
      const dir = sortOrder === "desc" ? -1 : 1;

      const sorted = [...baseFiltered];
      if (sortBy !== "name" || sortOrder !== "asc") {
        sorted.sort((a, b) => {
          let cmp = 0;
          switch (sortBy) {
            case "capture_time":
              cmp = (a.capture_time || "").localeCompare(b.capture_time || "");
              break;
            case "rating":
              cmp = (a.rating || 0) - (b.rating || 0);
              break;
            case "sharpness":
              cmp = (a.sharpness_score ?? a.neural_score ?? 0) - (b.sharpness_score ?? b.neural_score ?? 0);
              break;
            case "file_size":
              cmp = (a.file_size_bytes || 0) - (b.file_size_bytes || 0);
              break;
            default:
              cmp = a.base_name.localeCompare(b.base_name, undefined, { numeric: true, sensitivity: "base" });
              break;
          }
          if (cmp === 0) {
            cmp = a.base_name.localeCompare(b.base_name, undefined, { numeric: true, sensitivity: "base" });
          }
          return cmp * dir;
        });
      }

      return sorted;
    },

    /// 应用原有「分组折叠」叠放逻辑后的照片列表
    stackedGroups(state): PhotoGroup[] {
      const sorted = this.sortedFilteredGroups;
      // 如果未开启分组折叠模式，直接平铺展示全量照片
      if (!state.isGroupFoldedMode) {
        return sorted;
      }

      // 分组折叠逻辑: 未展开的组仅展示其 Best Shot 最佳代表帧 (若无可退化为组内第一张)
      const groupRepPhotoIdMap = new Map<string, string>();
      for (const photo of sorted) {
        const gid = photo.burst_group_id || photo.subject_group_id;
        if (!gid) continue;
        if (!groupRepPhotoIdMap.has(gid)) {
          groupRepPhotoIdMap.set(gid, photo.id);
        }
        if (photo.is_burst_best || photo.is_subject_best) {
          groupRepPhotoIdMap.set(gid, photo.id);
        }
      }

      return sorted.filter((photo) => {
        const gid = photo.burst_group_id || photo.subject_group_id;
        if (!gid) return true; // 独立散片正常显示
        // 如果该组已被展开，显示组内全部成员照片
        if (state.expandedGroupIds.includes(gid)) {
          return true;
        }
        // 如果处于折叠叠放状态，仅展示被选为代表帧的照片
        return photo.id === groupRepPhotoIdMap.get(gid);
      });
    },

    /// 按当前 gridGroupBy 生成网格分区列表 (每张照片只出现一次)
    gridSections(state): GridSection[] {
      if (state.gridGroupBy === "none") return [];

      const groupBy = state.gridGroupBy;
      const collapsedSet = new Set(state.collapsedSectionKeys);
      const avatarByPersonId = new Map<string, string>();
      for (const pc of state.personClusters) {
        avatarByPersonId.set(pc.personId, pc.avatarDataUrl);
      }

      const bucketMap = new Map<string, GridSection>();
      const ensureBucket = (meta: {
        key: string;
        kind: GridSectionKind;
        label: string;
        personId?: string;
        clusterId?: string;
      }): GridSection => {
        let bucket = bucketMap.get(meta.key);
        if (!bucket) {
          bucket = {
            key: meta.key,
            kind: meta.kind,
            label: meta.label,
            personId: meta.personId,
            avatarUrl: meta.personId ? avatarByPersonId.get(meta.personId) : undefined,
            clusterId: meta.clusterId,
            memberIds: [],
            photos: [],
            pickedCount: 0,
            rejectedCount: 0,
            collapsed: collapsedSet.has(meta.key),
            startIndex: -1,
          };
          bucketMap.set(meta.key, bucket);
        }
        return bucket;
      };

      for (const photo of this.sortedFilteredGroups) {
        const meta = sectionMetaOf(photo, groupBy, state.personAliases);
        const bucket = ensureBucket(meta);
        bucket.memberIds.push(photo.id);
        if (photo.flag === 1) bucket.pickedCount++;
        else if (photo.flag === -1) bucket.rejectedCount++;
      }

      for (const photo of this.stackedGroups) {
        const meta = sectionMetaOf(photo, groupBy, state.personAliases);
        const bucket = ensureBucket(meta);
        bucket.photos.push(photo);
      }

      const ordered: GridSection[] = [];
      if (groupBy === "person") {
        const added = new Set<string>();
        for (const pc of state.personClusters) {
          const key = `person:${pc.personId}`;
          const bucket = bucketMap.get(key);
          if (bucket && bucket.memberIds.length > 0) {
            ordered.push(bucket);
            added.add(key);
          }
        }
        for (const [key, bucket] of bucketMap.entries()) {
          if (added.has(key) || bucket.memberIds.length === 0) continue;
          if (key === "person:__group" || key === "person:__none") continue;
          ordered.push(bucket);
          added.add(key);
        }
        const groupShot = bucketMap.get("person:__group");
        if (groupShot && groupShot.memberIds.length > 0) ordered.push(groupShot);
        const noPerson = bucketMap.get("person:__none");
        if (noPerson && noPerson.memberIds.length > 0) ordered.push(noPerson);
      } else if (groupBy === "cluster") {
        for (const [key, bucket] of bucketMap.entries()) {
          if (key === "cluster:__single" || bucket.memberIds.length === 0) continue;
          ordered.push(bucket);
        }
        const singles = bucketMap.get("cluster:__single");
        if (singles && singles.memberIds.length > 0) ordered.push(singles);
      } else {
        for (const [key, bucket] of bucketMap.entries()) {
          if (key === "date:__unknown" || bucket.memberIds.length === 0) continue;
          ordered.push(bucket);
        }
        const unknown = bucketMap.get("date:__unknown");
        if (unknown && unknown.memberIds.length > 0) ordered.push(unknown);
      }

      let cursor = 0;
      for (const section of ordered) {
        if (section.collapsed || section.photos.length === 0) {
          section.startIndex = -1;
        } else {
          section.startIndex = cursor;
          cursor += section.photos.length;
        }
      }

      return ordered;
    },

    /// 根据当前所有过滤条件及分组折叠得出的动态展示序列 (全局各视图共用)
    filteredGroups(state): PhotoGroup[] {
      if (state.gridGroupBy === "none") {
        return this.stackedGroups;
      }
      return this.gridSections.flatMap((s) => (s.collapsed ? [] : s.photos));
    },

    /// 聚合组元数据映射表，方便网格卡片即时获取叠放张数与展开状态
    groupInfoMap(state): Map<string, { count: number; bestId: string | null; isExpanded: boolean; type: "burst" | "subject" }> {
      const map = new Map<string, { count: number; bestId: string | null; isExpanded: boolean; type: "burst" | "subject" }>();
      for (const bc of state.burstClusters) {
        map.set(bc.group_id, {
          count: bc.count,
          bestId: bc.best_photo_id,
          isExpanded: state.expandedGroupIds.includes(bc.group_id),
          type: "burst",
        });
      }
      for (const sc of state.subjectClusters) {
        if (!map.has(sc.group_id)) {
          map.set(sc.group_id, {
            count: sc.count,
            bestId: sc.best_photo_id,
            isExpanded: state.expandedGroupIds.includes(sc.group_id),
            type: "subject",
          });
        }
      }
      return map;
    },

    /// 当前选中的高亮照片实体 (在对比模式中作为基准图 A)
    currentPhoto(state): PhotoGroup | null {
      const list = this.filteredGroups;
      if (list.length === 0) return null;
      if (state.selectedIndex < 0) return list[0];
      if (state.selectedIndex >= list.length) return list[list.length - 1];
      return list[state.selectedIndex];
    },

    /// 对比图 A (基准/参考图，对应 selectedIndex)
    comparePhotoA(): PhotoGroup | null {
      return this.currentPhoto;
    },

    /// 对比图 B (候选/对比图，可通过 Ctrl+点击 任意照片设定)
    comparePhotoB(state): PhotoGroup | null {
      const list = this.filteredGroups;
      if (list.length <= 1) return null;
      if (
        state.compareIndex !== null &&
        state.compareIndex >= 0 &&
        state.compareIndex < list.length &&
        state.compareIndex !== state.selectedIndex
      ) {
        return list[state.compareIndex];
      }
      // 默认优雅降级：若未按 Ctrl 指定第二张，默认对比相邻的一张照片
      const defaultIdx = state.selectedIndex > 0 ? state.selectedIndex - 1 : 1;
      return list[defaultIdx] || null;
    },

    /// 智能分类数量徽章统计 (供左侧栏实时显示)
    smartCounts(state): { all: number; best: number; picked: number; rejected: number; unflagged: number; five_star: number; videos: number } {
      let best = 0;
      let picked = 0;
      let rejected = 0;
      let unflagged = 0;
      let five_star = 0;
      let videos = 0;

      for (const g of state.groups) {
        if (g.is_burst_best || g.is_subject_best) best++;
        if (g.video_file) videos++;
        if (g.flag === 1) picked++;
        else if (g.flag === -1) rejected++;
        else unflagged++;

        if (g.rating === 5) five_star++;
      }

      return {
        all: state.groups.length,
        best,
        picked,
        rejected,
        unflagged,
        five_star,
        videos,
      };
    },

    /// 是否存在任何激活的筛选条件
    hasActiveFilters(state): boolean {
      return (
        state.filter.min_rating > 0 ||
        state.filter.flags.length > 0 ||
        state.filter.colors.length > 0 ||
        state.filter.raw_plus_jpg_only ||
        Boolean(state.filter.video_only) ||
        Boolean(state.filter.photo_only) ||
        Boolean(state.filter.selected_person_id) ||
        (state.filter.search_query || "").trim().length > 0 ||
        state.filter.smart_collection !== "all"
      );
    },

    /// 导出统计摘要
    exportCounts(state): { total: number; picked: number; filtered: number } {
      return {
        total: state.groups.length,
        picked: state.groups.filter((g) => g.flag === 1).length,
        filtered: this.filteredGroups.length,
      };
    },
  },

  actions: {
    async loadAiSettings() {
      this.aiSettings = await invoke<AiSelectionSettings>("get_ai_selection_settings");
    },

    async saveAiSettings(input: {
      enabled: boolean;
      baseUrl: string;
      model: string;
      apiKey: string;
      clearApiKey: boolean;
      dualModelFusion?: boolean;
      vramProfile?: string;
      eyeModelTier?: "fast" | "enhanced";
    }) {
      this.aiSettings = await invoke<AiSelectionSettings>("save_ai_selection_settings", {
        enabled: input.enabled,
        baseUrl: input.baseUrl,
        model: input.model,
        apiKey: input.apiKey || null,
        clearApiKey: input.clearApiKey,
        dualModelFusion: input.dualModelFusion ?? this.aiSettings?.dualModelFusion ?? true,
        vramProfile: input.vramProfile ?? this.aiSettings?.vramProfile ?? "auto",
        eyeModelTier: input.eyeModelTier ?? this.aiSettings?.eyeModelTier ?? "fast",
      });
    },

    async createSpecializedVlm(baseModelTag: string, vramProfile?: string) {
      const specialized = await invoke<string>("create_specialized_vlm_profile", {
        baseModelTag,
        vramProfile: vramProfile ?? this.aiSettings?.vramProfile ?? "auto",
      });
      await this.probeLocalVlm();
      return specialized;
    },

    async setEyeModelTier(tier: "fast" | "enhanced") {
      const res = await invoke<{ eyeModelTier: "fast" | "enhanced"; eyeProAvailable: boolean }>(
        "set_eye_model_tier",
        { tier }
      );
      if (this.aiSettings) {
        this.aiSettings.eyeModelTier = res.eyeModelTier;
        this.aiSettings.eyeProAvailable = res.eyeProAvailable;
      }
      clearEyeDetectionCache();
      if (this.eyeAfEnabled && this.currentPhoto) {
        this.detectEyesForPhoto(this.currentPhoto);
      }
      return res;
    },

    async probeLocalVlm() {
      try {
        this.localVlmStatus = await invoke<LocalVlmStatus>("probe_local_vlm_status");
      } catch (err) {
        console.warn("探测本地增强模型服务失败:", err);
      }
      return this.localVlmStatus;
    },

    async startOllama() {
      this.ollamaStarting = true;
      try {
        this.localVlmStatus = await invoke<LocalVlmStatus>("ensure_ollama_running");
        return this.localVlmStatus;
      } finally {
        this.ollamaStarting = false;
      }
    },

    async installManagedOllama() {
      this.ollamaInstalling = true;
      this.ollamaInstallProgress = {
        status: "准备下载内置 Ollama 引擎...",
        completed: 0,
        total: 0,
        percent: 0,
        done: false,
        error: null,
      };
      try {
        this.localVlmStatus = await invoke<LocalVlmStatus>("install_managed_ollama");
        return this.localVlmStatus;
      } catch (err) {
        this.ollamaInstallProgress = {
          status: "安装失败",
          completed: 0,
          total: 0,
          percent: 0,
          done: true,
          error: String(err),
        };
        throw err;
      } finally {
        this.ollamaInstalling = false;
      }
    },

    consumeOllamaInstallProgress(progress: OllamaInstallProgress) {
      this.ollamaInstallProgress = progress;
      if (progress.done && !progress.error) {
        this.ollamaInstalling = false;
      }
    },

    async pullEnhancedModel(modelTag: string) {
      this.enhancedModelDownloading = modelTag;
      this.enhancedModelProgress = {
        model: modelTag,
        status: "准备下载...",
        completed: 0,
        total: 0,
        percent: 0,
        done: false,
        error: null,
      };
      try {
        await invoke("pull_enhanced_model", { modelTag });
        await this.probeLocalVlm();
      } catch (err) {
        this.enhancedModelProgress = {
          model: modelTag,
          status: "下载失败",
          completed: 0,
          total: 0,
          percent: 0,
          done: true,
          error: String(err),
        };
        throw err;
      } finally {
        this.enhancedModelDownloading = "";
      }
    },

    consumeEnhancedModelProgress(progress: EnhancedModelProgress) {
      this.enhancedModelProgress = progress;
      if (progress.done && !progress.error) {
        this.enhancedModelDownloading = "";
      }
    },

    async deleteEnhancedModel(modelTag: string) {
      await invoke("delete_enhanced_model", { modelTag });
      await this.probeLocalVlm();
    },

    openSettingsSection(section: string) {
      this.settingsScrollSection = section;
      this.settingsModalOpen = true;
    },

    async testAiConnection() {
      return await invoke<string>("test_ai_connection");
    },

    async startAiSelection(photos: PhotoGroup[]) {
      if (photos.length === 0) throw new Error("至少需要一张照片");
      if (photos.length > 500) throw new Error("每次最多分析 500 张，请分批选择");
      this.aiSelectionResults = [];
      this.aiSelectionProgress = { completed: 0, total: photos.length, batch: 0, batches: Math.ceil(photos.length / 8) };
      this.aiSelectionError = "";
      this.aiSelectionBusy = true;
      try {
        await invoke("start_ai_selection", { photos });
      } catch (error) {
        this.aiSelectionError = String(error);
        throw error;
      } finally {
        this.aiSelectionBusy = false;
      }
    },

    consumeAiProgress(progress: AiBatchProgress) {
      this.aiSelectionProgress = { completed: progress.completed, total: progress.total, batch: progress.batch, batches: progress.batches };
      if (progress.error) this.aiSelectionError = progress.error;
      if (progress.results.length) this.aiSelectionResults.push(...progress.results.map((result) => ({
        ...result, selected: false, applyRating: false, applyFlag: false,
      })));
      if (progress.finished) this.aiSelectionBusy = false;
    },

    async applyAiResults() {
      const selected = this.aiSelectionResults.filter((result) => result.selected && (result.applyRating || result.applyFlag));
      if (!selected.length) return;
      const records: [string, string, string, number, FlagStatus, string][] = [];
      const updates: { photo: PhotoGroup; rating: number; flag: FlagStatus }[] = [];
      for (const result of selected) {
        const photo = this.groups.find((group) => group.id === result.id);
        if (!photo) continue;
        const rating = result.applyRating ? result.suggestedRating : photo.rating;
        const flag = result.applyFlag ? result.suggestedFlag : photo.flag;
        const signature = photo.folder_path.replace(/\\/g, "/") + ":" + photo.base_name.toUpperCase();
        records.push([signature, photo.base_name, photo.folder_path, rating, flag, photo.color_label]);
        updates.push({ photo, rating, flag });
      }
      if (!records.length) return;
      await invoke("batch_update_photo_status", { records });
      for (const { photo, rating, flag } of updates) { photo.rating = rating; photo.flag = flag; }
      for (const result of selected) result.selected = false;
    },

    /// 触发原生多线程目录扫描 (调用 Rust 后端 scan_directory 命令)
    async loadFolder(folderPath: string, recursive = false) {
      if (!folderPath) return;
      this.isScanning = true;
      this.scanError = null;
      try {
        const result = await invoke<ScanResult>("scan_directory", {
          path: folderPath,
          recursive,
        });

        this.currentFolderPath = result.folder_path;
        this.groups = result.groups;
        this.burstClusters = [];
        this.subjectClusters = [];
        this.personClusters = [];
        this.filter.selected_person_id = null;
        this.expandedGroupIds = [];
        this.loadCollapsedSections();
        this.selectedIndex = 0;
        this.ensureValidSelection();
        await this.loadRecentWorkspaces();
      } catch (err) {
        console.error("加载目录失败:", err);
        this.scanError = String(err);
        throw err;
      } finally {
        this.isScanning = false;
      }
    },

    /// 切换选中照片索引 (支持 isCtrlOrMeta 区分普通选中与按 Ctrl 选第二张对比)
    selectIndex(index: number, isCtrlOrMeta = false) {
      const max = this.filteredGroups.length - 1;
      if (max < 0) {
        this.selectedIndex = 0;
        this.compareIndex = null;
        return;
      }
      const target = Math.max(0, Math.min(index, max));

      if (isCtrlOrMeta) {
        // 按住 Ctrl/Cmd 点击：选定该张作为第二张对比照片，并自动进入对比视图
        if (target !== this.selectedIndex) {
          this.compareIndex = target;
          this.viewMode = "compare";
        }
      } else {
        // 普通点击：切为主选当前照片
        this.selectedIndex = target;
        // 如果当前照片刚好和已选对比图重合，清除对比下标
        if (this.compareIndex === target) {
          this.compareIndex = null;
        }
      }
    },

    /// 设置第二张对比照片索引
    setCompareIndex(index: number | null) {
      this.compareIndex = index;
    },

    /// 互换对比模式下的两张照片位置 (S 快捷键)
    swapComparePhotos() {
      const list = this.filteredGroups;
      if (list.length <= 1) return;
      const curBIdx =
        this.compareIndex !== null && this.compareIndex !== this.selectedIndex
          ? this.compareIndex
          : this.selectedIndex > 0
          ? this.selectedIndex - 1
          : 1;

      const temp = this.selectedIndex;
      this.selectedIndex = curBIdx;
      this.compareIndex = temp;
    },

    /// 对比模式下候选图前进 (保持基准图 A 不变)
    nextCompareCandidate() {
      const list = this.filteredGroups;
      if (list.length <= 1) return;
      const currentB =
        this.compareIndex !== null
          ? this.compareIndex
          : this.selectedIndex > 0
          ? this.selectedIndex - 1
          : 1;
      let next = currentB + 1;
      if (next === this.selectedIndex) next++;
      if (next < list.length) {
        this.compareIndex = next;
      }
    },

    /// 对比模式下候选图后退 (保持基准图 A 不变)
    prevCompareCandidate() {
      const list = this.filteredGroups;
      if (list.length <= 1) return;
      const currentB =
        this.compareIndex !== null
          ? this.compareIndex
          : this.selectedIndex > 0
          ? this.selectedIndex - 1
          : 1;
      let prev = currentB - 1;
      if (prev === this.selectedIndex) prev--;
      if (prev >= 0) {
        this.compareIndex = prev;
      }
    },

    /// 更新网格缩略图尺寸 (并持久化至本地)
    setGridItemSize(size: number) {
      const clamped = Math.max(110, Math.min(480, size));
      this.gridItemSize = clamped;
      try {
        localStorage.setItem("photoselect_grid_size", String(clamped));
      } catch {
        // ignore
      }
    },

    /// 下一张照片
    nextPhoto() {
      const max = this.filteredGroups.length - 1;
      if (this.selectedIndex < max) {
        this.selectedIndex++;
      }
    },

    /// 上一张照片
    prevPhoto() {
      if (this.selectedIndex > 0) {
        this.selectedIndex--;
      }
    },

    /// 针对特定照片实体设置星级评分 (0-5) 并持久化至本地 SQLite
    async setRatingForPhoto(photo: PhotoGroup | null, rating: number, recordHistory = true) {
      if (!photo) return;
      const before = { flag: photo.flag, rating: photo.rating, color_label: photo.color_label };
      photo.rating = rating;
      if (recordHistory) {
        this.pushUndoEntry(`设为 ${rating} 星`, [
          { id: photo.id, before, after: { flag: photo.flag, rating, color_label: photo.color_label } },
        ]);
      }

      const sig = `${photo.folder_path.replace(/\\/g, "/")}:${photo.base_name.toUpperCase()}`;
      try {
        await invoke("update_photo_rating", {
          signature: sig,
          baseName: photo.base_name,
          folderPath: photo.folder_path,
          rating,
        });
      } catch (err) {
        console.error("更新星级持久化失败:", err);
      }
    },

    /// 检查并校正选中索引 (防止过滤或折叠后索引越界)
    ensureValidSelection() {
      const len = this.filteredGroups.length;
      if (len === 0) {
        this.selectedIndex = 0;
        this.compareIndex = null;
        return;
      }
      if (this.selectedIndex >= len) {
        this.selectedIndex = len - 1;
      } else if (this.selectedIndex < 0) {
        this.selectedIndex = 0;
      }
      if (this.compareIndex !== null) {
        if (this.compareIndex >= len || this.compareIndex === this.selectedIndex) {
          this.compareIndex = null;
        }
      }
    },

    setSmartCollection(type: "all" | "best" | "picked" | "rejected" | "unflagged" | "five_star" | "videos") {
      this.filter.smart_collection = type;
      this.ensureValidSelection();
    },

    /// 一键清除全部筛选条件 (保留排序方式与分组方式)
    resetFilters() {
      const prevId = this.currentPhoto?.id ?? null;
      this.filter.min_rating = 0;
      this.filter.flags = [];
      this.filter.colors = [];
      this.filter.raw_plus_jpg_only = false;
      this.filter.video_only = false;
      this.filter.photo_only = false;
      this.filter.selected_person_id = null;
      this.filter.search_query = "";
      this.filter.smart_collection = "all";
      this.restoreSelection(prevId);
      this.showToast("已清除全部筛选条件");
    },

    toggleFlagFilter(flag: FlagStatus) {
      const idx = this.filter.flags.indexOf(flag);
      if (idx >= 0) {
        this.filter.flags.splice(idx, 1);
      } else {
        this.filter.flags.push(flag);
      }
      this.ensureValidSelection();
    },

    toggleColorFilter(color: ColorLabel) {
      const idx = this.filter.colors.indexOf(color);
      if (idx >= 0) {
        this.filter.colors.splice(idx, 1);
      } else {
        this.filter.colors.push(color);
      }
      this.ensureValidSelection();
    },

    /// 设置当前照片星级评分 (0-5)
    async setRating(rating: number) {
      if (this.selectedIds.length > 1) {
        await this.batchSetRating(rating);
        return;
      }
      const current = this.currentPhoto;
      if (!current) return;
      const currentId = current.id;
      await this.setRatingForPhoto(current, rating);
      if (this.autoAdvance && this.viewMode === "loupe") {
        const stillInList = this.filteredGroups.some((p) => p.id === currentId);
        if (stillInList) {
          this.nextPhoto();
        } else {
          this.ensureValidSelection();
        }
      }
    },

    /// 针对特定照片实体设置旗标状态 (Pick: 1, Reject: -1, Unflag: 0) 并持久化
    async setFlagForPhoto(photo: PhotoGroup | null, flag: FlagStatus, recordHistory = true) {
      if (!photo) return;
      const before = { flag: photo.flag, rating: photo.rating, color_label: photo.color_label };
      const targetFlag: FlagStatus = photo.flag === flag ? 0 : flag;
      photo.flag = targetFlag;
      if (recordHistory) {
        const label = targetFlag === 1 ? "标记留用" : targetFlag === -1 ? "标记淘汰" : "取消旗标";
        this.pushUndoEntry(label, [
          { id: photo.id, before, after: { flag: targetFlag, rating: photo.rating, color_label: photo.color_label } },
        ]);
      }

      const sig = `${photo.folder_path.replace(/\\/g, "/")}:${photo.base_name.toUpperCase()}`;
      try {
        await invoke("update_photo_flag", {
          signature: sig,
          baseName: photo.base_name,
          folderPath: photo.folder_path,
          flag: targetFlag,
        });
      } catch (err) {
        console.error("更新旗标持久化失败:", err);
      }
    },

    /// 设置当前照片旗标状态
    async setFlag(flag: FlagStatus) {
      if (this.selectedIds.length > 1) {
        await this.batchSetFlag(flag);
        return;
      }
      const current = this.currentPhoto;
      if (!current) return;
      const currentId = current.id;
      await this.setFlagForPhoto(current, flag);
      if (this.autoAdvance && this.viewMode === "loupe") {
        const stillInList = this.filteredGroups.some((p) => p.id === currentId);
        if (stillInList) {
          this.nextPhoto();
        } else {
          this.ensureValidSelection();
        }
      }
    },

    /// 针对特定照片实体设置色标并持久化
    async setColorLabelForPhoto(photo: PhotoGroup | null, color: ColorLabel, recordHistory = true) {
      if (!photo) return;
      const before = { flag: photo.flag, rating: photo.rating, color_label: photo.color_label };
      const targetColor: ColorLabel = photo.color_label === color ? "none" : color;
      photo.color_label = targetColor;
      if (recordHistory) {
        this.pushUndoEntry(`色标 ${targetColor}`, [
          { id: photo.id, before, after: { flag: photo.flag, rating: photo.rating, color_label: targetColor } },
        ]);
      }

      const sig = `${photo.folder_path.replace(/\\/g, "/")}:${photo.base_name.toUpperCase()}`;
      try {
        await invoke("update_photo_color_label", {
          signature: sig,
          baseName: photo.base_name,
          folderPath: photo.folder_path,
          colorLabel: targetColor,
        });
      } catch (err) {
        console.error("更新色标持久化失败:", err);
      }
    },

    /// 设置当前照片色彩标签
    async setColorLabel(color: ColorLabel) {
      if (this.selectedIds.length > 1) {
        await this.batchSetColorLabel(color);
        return;
      }
      await this.setColorLabelForPhoto(this.currentPhoto, color);
    },

    /// 获取系统物理磁盘与 SD 卡读卡器挂载点
    async loadMountPoints() {
      try {
        this.mountPoints = await invoke<string[]>("check_mount_points");
      } catch (err) {
        console.error("获取挂载设备失败:", err);
      }
    },

    /// 获取历史工作区记录
    async loadRecentWorkspaces() {
      try {
        this.recentWorkspaces = await invoke<WorkspaceRecord[]>("get_recent_workspaces");
      } catch (err) {
        console.error("获取历史工作区失败:", err);
      }
    },

    /// 生成 photoselect:// 零拷贝原生二进制图片/视频流 URL
    getPreviewUrl(photo: PhotoGroup | null): string {
      if (!photo) return "";
      const path = photo.video_file || ((this.rawPreviewMode && photo.raw_image) || photo.std_image || photo.raw_image);
      if (!path) return "";
      try {
        if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__?.convertFileSrc) {
          return convertFileSrc(path, "photoselect");
        }
      } catch (e) {
        console.warn("convertFileSrc failed, falling back:", e);
      }
      // 优雅降级回退 (Windows 下 WebView2 映射到 http://photoselect.localhost/)
      const isWindows = typeof navigator !== "undefined" && navigator.userAgent.toLowerCase().includes("win");
      const encoded = encodeURIComponent(path);
      return isWindows
        ? `http://photoselect.localhost/${encoded}`
        : `photoselect://localhost/${encoded}`;
    },

    setRawPreviewMode(enabled: boolean) {
      this.rawPreviewMode = enabled;
      try {
        localStorage.setItem("photoselect_raw_preview_mode", enabled ? "true" : "false");
      } catch {
        // ignore
      }
    },

    /// 生成轻量级高速缩略图 URL (胶片条与网格卡片专用，避免解压 30MB 原图导致卡顿)
    getThumbnailUrl(photo: PhotoGroup | null): string {
      if (!photo) return "";
      const path = photo.video_file || photo.std_image || photo.raw_image;
      if (!path) return "";
      try {
        if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__?.convertFileSrc) {
          const base = convertFileSrc(path, "photoselect");
          return `${base}?type=thumb`;
        }
      } catch (e) {
        // fallback
      }
      const isWindows = typeof navigator !== "undefined" && navigator.userAgent.toLowerCase().includes("win");
      const encoded = encodeURIComponent(path);
      return isWindows
        ? `http://photoselect.localhost/${encoded}?type=thumb`
        : `photoselect://localhost/${encoded}?type=thumb`;
    },

    /// 判断是否为视频文件
    isVideo(photo: PhotoGroup | null): boolean {
      return !!photo?.video_file;
    },

    /// 切换系统主题 (dark / light) 并持久化
    setTheme(newTheme: "dark" | "light") {
      this.theme = newTheme;
      try {
        localStorage.setItem("photoselect_theme", newTheme);
      } catch (e) {
        // ignore
      }
      if (typeof document !== "undefined") {
        if (newTheme === "light") {
          document.documentElement.classList.add("theme-light");
        } else {
          document.documentElement.classList.remove("theme-light");
        }
      }

      // 切换模式时自动同步视口基准中性底色 (避免在白昼模式下呈现黑洞大视口)
      if (newTheme === "light" && (this.viewportBg === "#1E1E1E" || !this.viewportBg)) {
        this.setViewportBg("#E5E5EA");
      } else if (newTheme === "dark" && this.viewportBg === "#E5E5EA") {
        this.setViewportBg("#1E1E1E");
      }
    },

    /// 初始化新手引导与更新后首次打开提示
    initOnboarding() {
      try {
        const done = localStorage.getItem("photoselect_onboarding_done");
        const lastSeen = localStorage.getItem("photoselect_last_seen_version") || "";
        if (!done) {
          this.onboardingStep = 0;
          this.onboardingOpen = true;
        } else if (lastSeen !== APP_VERSION) {
          this.whatsNewPreviousVersion = lastSeen;
          this.whatsNewOpen = true;
        }
      } catch {
        // ignore storage errors
      }
    },

    openOnboarding() {
      this.whatsNewOpen = false;
      this.onboardingStep = 0;
      this.onboardingOpen = true;
    },

    completeOnboarding() {
      this.onboardingOpen = false;
      try {
        localStorage.setItem("photoselect_onboarding_done", "1");
        localStorage.setItem("photoselect_last_seen_version", APP_VERSION);
      } catch {
        // ignore storage errors
      }
    },

    openWhatsNew() {
      this.whatsNewPreviousVersion = "";
      this.whatsNewOpen = true;
    },

    dismissWhatsNew() {
      this.whatsNewOpen = false;
      try {
        localStorage.setItem("photoselect_last_seen_version", APP_VERSION);
      } catch {
        // ignore storage errors
      }
    },

    /// 初始化系统主题
    initTheme() {
      if (typeof document !== "undefined") {
        if (this.theme === "light") {
          document.documentElement.classList.add("theme-light");
          if (this.viewportBg === "#1E1E1E" || !this.viewportBg) {
            this.viewportBg = "#E5E5EA";
          }
        } else {
          document.documentElement.classList.remove("theme-light");
          if (this.viewportBg === "#E5E5EA") {
            this.viewportBg = "#1E1E1E";
          }
        }
      }
    },

    /// 设置单图视口基准底色并持久化
    setViewportBg(bg: string) {
      this.viewportBg = bg;
      try {
        localStorage.setItem("photoselect_viewport_bg", bg);
      } catch (e) {
        // ignore
      }
    },

    /// 页面与字体缩放级别设定 (100 | 125 | 150 | 200) 并持久化
    setUiScale(scale: number) {
      const allowedScales = [100, 125, 150, 200];
      const target = allowedScales.includes(scale) ? scale : 100;
      this.uiScale = target;
      try {
        localStorage.setItem("photoselect_ui_scale", String(target));
      } catch (e) {
        // ignore
      }
      this.applyUiScale(target);
    },

    /// 将缩放比例应用到视图 (支持 Tauri WebView2 原生 setZoom 与 CSS zoom 双模自适应)
    async applyUiScale(scale: number) {
      const factor = scale / 100;
      let nativeApplied = false;
      try {
        const webview = getCurrentWebview();
        if (webview && typeof webview.setZoom === "function") {
          await webview.setZoom(factor);
          nativeApplied = true;
        }
      } catch (e) {
        // 在非 Tauri Webview 环境静默回退
      }

      if (typeof document !== "undefined") {
        if (!nativeApplied) {
          (document.documentElement.style as any).zoom = `${factor}`;
        } else {
          // 原生 webview 已缩放，重置 CSS zoom 避免二次放大
          (document.documentElement.style as any).zoom = "1";
        }
        document.documentElement.style.setProperty("--app-ui-scale", `${factor}`);
        document.documentElement.setAttribute("data-ui-scale", `${scale}`);

        // 关键：通知所有 Canvas / WebGL 视口与虚拟列表重算尺寸
        window.dispatchEvent(new Event("resize"));
        setTimeout(() => {
          window.dispatchEvent(new Event("resize"));
        }, 50);
      }
    },

    /// 初始化 UI 缩放比例
    initUiScale() {
      this.applyUiScale(this.uiScale);
    },

    /// 快捷键步进放大 (100% -> 125% -> 150% -> 200%)
    zoomInUiScale() {
      const scales = [100, 125, 150, 200];
      const currentIdx = scales.indexOf(this.uiScale);
      if (currentIdx < scales.length - 1) {
        this.setUiScale(scales[currentIdx + 1]);
      }
    },

    /// 快捷键步进缩小 (200% -> 150% -> 125% -> 100%)
    zoomOutUiScale() {
      const scales = [100, 125, 150, 200];
      const currentIdx = scales.indexOf(this.uiScale);
      if (currentIdx > 0) {
        this.setUiScale(scales[currentIdx - 1]);
      }
    },

    /// 快捷键重置为 100%
    resetUiScale() {
      this.setUiScale(100);
    },

    /// 切换人眼对焦识别开关并持久化
    toggleEyeAf() {
      this.eyeAfEnabled = !this.eyeAfEnabled;
      try {
        localStorage.setItem("photoselect_eye_af", this.eyeAfEnabled ? "true" : "false");
      } catch (e) {
        // ignore
      }
      this.detectEyesForPhoto(this.eyeAfEnabled ? this.currentPhoto : null);
    },

    /// 切换人眼特写检查面板展开/收起
    toggleEyePanel() {
      this.eyePanelOpen = !this.eyePanelOpen;
      try {
        localStorage.setItem("photoselect_eye_panel", this.eyePanelOpen ? "true" : "false");
      } catch (e) {
        // ignore
      }
    },

    /// 针对指定照片异步执行人眼识别与对焦计算 (附带防抖，快速切图不卡顿)
    detectEyesForPhoto(photo: PhotoGroup | null) {
      const requestId = ++detectRequestId;
      if (detectEyesTimer) {
        clearTimeout(detectEyesTimer);
        detectEyesTimer = null;
      }
      if (!photo || !this.eyeAfEnabled) {
        this.currentFaces = [];
        this.isDetectingEyes = false;
        this.eyeDetectionFailed = false;
        return;
      }
      // Never keep the previous photo's boxes visible while a new image is pending.
      this.currentFaces = [];
      this.isDetectingEyes = false;
      this.eyeDetectionFailed = false;
      this.targetLockOnEye = null;

      detectEyesTimer = setTimeout(async () => {
        if (requestId !== detectRequestId || !this.eyeAfEnabled) return;
        const previewUrl = this.getPreviewUrl(photo);
        if (!previewUrl) {
          if (requestId === detectRequestId) this.eyeDetectionFailed = true;
          return;
        }

        this.isDetectingEyes = true;
        try {
          const img = new Image();
          img.crossOrigin = "anonymous";
          await new Promise<void>((resolve, reject) => {
            img.onload = () => resolve();
            img.onerror = (e) => reject(e);
            img.src = previewUrl;
          });
          if (requestId !== detectRequestId || !this.eyeAfEnabled) return;

          const sig = `${photo.folder_path}/${photo.base_name}`;
          const rawFilePath = photo.std_image || photo.raw_image;
          const result = await detectEyesInImage(
            img,
            sig,
            () => requestId === detectRequestId && this.eyeAfEnabled && this.currentPhoto?.id === photo.id,
            this.selectedComputeBackend,
            rawFilePath,
          );

          // 竞态锁：确保当前仍停留在同一张照片
          if (requestId === detectRequestId && this.currentPhoto?.id === photo.id) {
            this.currentFaces = result.faces;
          }
        } catch (err) {
          if (requestId === detectRequestId && (err as DOMException)?.name !== "AbortError") {
            console.warn("人眼自动识别失败:", err);
            this.eyeDetectionFailed = true;
          }
        } finally {
          if (requestId === detectRequestId) this.isDetectingEyes = false;
        }
      }, 150);
    },

    /// 触发人眼吸附 Smart Lock-On 居中放大
    lockOnEye(eye: DetectedEye | null) {
      if (!eye) return;
      this.targetLockOnEye = { x: eye.x, y: eye.y };
    },

    /// 探测本机 Intel NPU / DirectML GPU / 多核 CPU 算力驱动支持情况
    async loadComputeCapabilities() {
      try {
        const caps = await invoke<ComputeCapabilities>("get_compute_capabilities");
        this.computeCapabilities = caps;
        if (caps.selectedBackend) {
          this.selectedComputeBackend = caps.selectedBackend;
        }
      } catch (err) {
        console.warn("加载算力驱动设备信息失败:", err);
      }
    },

    /// 切换聚合识别与选优模型的硬件驱动方式 ("auto" | "npu" | "gpu" | "cpu_ai" | "cpu_classic")
    async setComputeBackend(backend: ComputeBackendMode) {
      this.selectedComputeBackend = backend;
      clearEyeDetectionCache();
      try {
        localStorage.setItem("photoselect_compute_backend", backend);
      } catch {}
      try {
        const caps = await invoke<ComputeCapabilities>("set_compute_backend", { backend });
        this.computeCapabilities = caps;
      } catch (err) {
        console.warn("保存算力驱动设置失败:", err);
      }
      if (this.eyeAfEnabled && this.currentPhoto) {
        this.detectEyesForPhoto(this.currentPhoto);
      }
    },

    /// 切换聚类时是否自动写入神经网络识别的场景分类标签
    setAutoTagScene(enabled: boolean) {
      this.autoTagScene = enabled;
      try {
        localStorage.setItem("photoselect_auto_tag_scene", enabled ? "true" : "false");
      } catch {}
    },

    /// 触发高速连拍动作聚合识别 (支持 NPU/GPU/CPU 驱动焦点锐度选优并标定 Best Shot)
    async clusterBursts(config?: BurstConfig) {
      if (!this.groups.length) return [];
      this.isBurstClustering = true;
      try {
        const mergedConfig: BurstConfig = {
          threshold_ms: 500,
          min_burst_count: 2,
          auto_flag_best: false,
          ...config,
          compute_backend: config?.compute_backend || this.selectedComputeBackend,
        };
        const [updatedPhotos, clusters, telemetry] = await invoke<
          [PhotoGroup[], BurstCluster[], InferenceTelemetry]
        >("cluster_burst_photos", {
          photos: this.groups,
          config: mergedConfig,
        });
        this.groups = updatedPhotos;
        this.burstClusters = clusters;
        if (telemetry) {
          this.lastInferenceTelemetry = telemetry;
        }
        return clusters;
      } catch (err) {
        console.error("连拍聚合识别失败:", err);
        throw err;
      } finally {
        this.isBurstClustering = false;
      }
    },

    /// 为指定单张照片在其原图同目录下写入/更新行业标准 XMP 侧车文件 (含星级、旗标、色彩标签及生态关键字)
    async writePhotoXmp(photo?: PhotoGroup | null, extraKeywords?: string[]): Promise<string | null> {
      const target = photo || this.currentPhoto;
      if (!target) return null;
      try {
        const xmpPath = await invoke<string>("write_photo_xmp", {
          photo: target,
          extraKeywords: extraKeywords || null,
        });
        target.xmp_sidecar = xmpPath;
        return xmpPath;
      } catch (err) {
        console.error("写入 XMP 侧车文件失败:", err);
        throw err;
      }
    },

    /// 为指定照片更新标签/关键字 (持久化至 SQLite)
    async updatePhotoTags(photo: PhotoGroup | null, tags: string[]) {
      if (!photo) return;
      photo.tags = [...tags];
      const sig = `${photo.folder_path.replace(/\\/g, "/")}:${photo.base_name.toUpperCase()}`;
      try {
        await invoke("update_photo_tags", {
          signature: sig,
          baseName: photo.base_name,
          folderPath: photo.folder_path,
          tags,
        });
      } catch (err) {
        console.error("更新照片标签持久化失败:", err);
      }
    },

    /// 为指定照片添加标签 (若不存在)
    async addPhotoTag(photo: PhotoGroup | null, tag: string) {
      if (!photo || !tag.trim()) return;
      const cleanTag = tag.trim();
      const currentTags = photo.tags || [];
      if (!currentTags.includes(cleanTag)) {
        await this.updatePhotoTags(photo, [...currentTags, cleanTag]);
      }
    },

    /// 为指定照片移除标签
    async removePhotoTag(photo: PhotoGroup | null, tag: string) {
      if (!photo) return;
      const currentTags = photo.tags || [];
      const filtered = currentTags.filter((t) => t !== tag);
      await this.updatePhotoTags(photo, filtered);
    },

    /// 切换「分组折叠选片」视图模式
    toggleGroupFoldedMode(enabled?: boolean) {
      const target = typeof enabled === "boolean" ? enabled : !this.isGroupFoldedMode;
      this.isGroupFoldedMode = target;
      try {
        localStorage.setItem("photoselect_group_folded", target ? "true" : "false");
      } catch {}
      this.ensureValidSelection();
    },

    /// 展开或折叠单个连拍/同主体动作组
    toggleGroupExpanded(groupId: string) {
      const idx = this.expandedGroupIds.indexOf(groupId);
      if (idx >= 0) {
        this.expandedGroupIds.splice(idx, 1);
      } else {
        this.expandedGroupIds.push(groupId);
      }
      this.ensureValidSelection();
    },

    /// 展开全部组
    expandAllGroups() {
      const allGroupIds = new Set<string>();
      for (const g of this.groups) {
        const gid = g.burst_group_id || g.subject_group_id;
        if (gid) allGroupIds.add(gid);
      }
      this.expandedGroupIds = Array.from(allGroupIds);
    },

    /// 折叠全部组
    collapseAllGroups() {
      this.expandedGroupIds = [];
    },

    /// 切换网格分区方式
    setGridGroupBy(mode: GridGroupBy) {
      if (this.gridGroupBy === mode) return;
      const prevId = this.currentPhoto?.id ?? null;
      this.gridGroupBy = mode;
      try {
        localStorage.setItem("photoselect_grid_group_by", mode);
      } catch {
        // ignore
      }
      this.loadCollapsedSections();
      this.restoreSelection(prevId);
    },

    /// 读取当前文件夹 + 分组方式的折叠状态
    loadCollapsedSections() {
      if (typeof localStorage === "undefined" || this.gridGroupBy === "none" || !this.currentFolderPath) {
        this.collapsedSectionKeys = [];
        return;
      }
      try {
        const raw = localStorage.getItem(sectionStorageKey(this.gridGroupBy, this.currentFolderPath));
        const parsed = raw ? JSON.parse(raw) : [];
        this.collapsedSectionKeys = Array.isArray(parsed)
          ? parsed.filter((k): k is string => typeof k === "string")
          : [];
      } catch {
        this.collapsedSectionKeys = [];
      }
    },

    /// 持久化当前文件夹 + 分组方式的折叠状态
    persistCollapsedSections() {
      if (typeof localStorage === "undefined" || this.gridGroupBy === "none" || !this.currentFolderPath) {
        return;
      }
      try {
        localStorage.setItem(
          sectionStorageKey(this.gridGroupBy, this.currentFolderPath),
          JSON.stringify(this.collapsedSectionKeys)
        );
      } catch {
        // ignore
      }
    },

    /// 折叠或展开后按 id 尽量保持选中项；否则跳至 fallbackKey 附近可见组
    restoreSelection(prevId: string | null, fallbackKey?: string) {
      const list = this.filteredGroups;
      if (list.length === 0) {
        this.selectedIndex = 0;
        this.compareIndex = null;
        return;
      }
      if (prevId) {
        const idx = list.findIndex((p) => p.id === prevId);
        if (idx >= 0) {
          this.selectedIndex = idx;
          if (this.compareIndex !== null && (this.compareIndex >= list.length || this.compareIndex === idx)) {
            this.compareIndex = null;
          }
          return;
        }
      }
      if (fallbackKey) {
        const sections = this.gridSections;
        const sIdx = sections.findIndex((s) => s.key === fallbackKey);
        if (sIdx >= 0) {
          let target: GridSection | null = null;
          for (let i = sIdx + 1; i < sections.length; i++) {
            const s = sections[i];
            if (!s.collapsed && s.photos.length > 0 && s.startIndex >= 0) {
              target = s;
              break;
            }
          }
          if (!target) {
            for (let i = sIdx - 1; i >= 0; i--) {
              const s = sections[i];
              if (!s.collapsed && s.photos.length > 0 && s.startIndex >= 0) {
                target = s;
                break;
              }
            }
          }
          if (target) {
            this.selectedIndex = target.startIndex;
            this.selectedIds = [target.photos[0].id];
            this.lastAnchorIndex = target.startIndex;
            this.compareIndex = null;
            return;
          }
        }
      }
      this.ensureValidSelection();
      const cur = list[this.selectedIndex];
      this.selectedIds = cur ? [cur.id] : [];
      this.lastAnchorIndex = cur ? this.selectedIndex : null;
    },

    /// 折叠/展开单个分区
    toggleSectionCollapsed(key: string) {
      const prevId = this.currentPhoto?.id ?? null;
      const idx = this.collapsedSectionKeys.indexOf(key);
      let collapsing = false;
      if (idx >= 0) {
        this.collapsedSectionKeys = this.collapsedSectionKeys.filter((k) => k !== key);
      } else {
        this.collapsedSectionKeys = [...this.collapsedSectionKeys, key];
        collapsing = true;
      }
      this.persistCollapsedSections();
      this.restoreSelection(prevId, collapsing ? key : undefined);
    },

    /// 折叠全部分区
    collapseAllSections() {
      const prevId = this.currentPhoto?.id ?? null;
      this.collapsedSectionKeys = this.gridSections.map((s) => s.key);
      this.persistCollapsedSections();
      this.restoreSelection(prevId);
    },

    /// 展开全部分区
    expandAllSections() {
      const prevId = this.currentPhoto?.id ?? null;
      this.collapsedSectionKeys = [];
      this.persistCollapsedSections();
      this.restoreSelection(prevId);
    },

    /// 全部折叠 / 全部展开切换
    toggleAllSections() {
      if (this.gridGroupBy === "none") {
        this.showToast("请先在网格中选择分组方式");
        return;
      }
      const sections = this.gridSections;
      if (sections.length === 0) return;
      const allCollapsed = sections.every((s) => s.collapsed);
      if (allCollapsed) {
        this.expandAllSections();
      } else {
        this.collapseAllSections();
      }
    },

    /// 获取当前选中照片所属的分区 key
    currentSectionKey(): string | null {
      const cur = this.currentPhoto;
      if (!cur || this.gridGroupBy === "none") return null;
      for (const s of this.gridSections) {
        if (s.memberIds.includes(cur.id)) return s.key;
      }
      return null;
    },

    /// 跳转到上一组 (-1) 或下一组 (1)
    jumpToSection(dir: 1 | -1) {
      if (this.gridGroupBy === "none") {
        this.showToast("请先在网格中选择分组方式");
        return;
      }
      const sections = this.gridSections;
      if (sections.length === 0) return;
      const curKey = this.currentSectionKey();
      const curIdx = curKey ? sections.findIndex((s) => s.key === curKey) : dir === 1 ? -1 : sections.length;

      for (let i = curIdx + dir; i >= 0 && i < sections.length; i += dir) {
        const s = sections[i];
        if (!s.collapsed && s.photos.length > 0 && s.startIndex >= 0) {
          this.selectedIndex = s.startIndex;
          this.selectedIds = [s.photos[0].id];
          this.lastAnchorIndex = s.startIndex;
          if (this.compareIndex === s.startIndex) {
            this.compareIndex = null;
          }
          return;
        }
      }
    },

    /// 折叠/展开当前选中照片所在的分区
    toggleCurrentSection() {
      if (this.gridGroupBy === "none") {
        this.showToast("请先在网格中选择分组方式");
        return;
      }
      const key = this.currentSectionKey();
      if (!key) return;
      this.toggleSectionCollapsed(key);
    },

    /// 触发严格去重与同主体视觉聚类分析 (支持 NPU/GPU/CPU 驱动 128-D 语义嵌入与 dHash 混合聚类)
    async detectSimilarityAndDuplicates(config?: SimilarityConfig) {
      if (!this.groups.length) return [];
      this.isAnalyzingSimilarity = true;
      try {
        const mergedConfig: SimilarityConfig = {
          dedup_threshold: 3,
          subject_threshold: 12,
          time_window_secs: 60,
          min_group_count: 2,
          auto_reject_duplicates: false,
          auto_flag_best: false,
          ...config,
          compute_backend: config?.compute_backend || this.selectedComputeBackend,
          auto_tag_scene: config?.auto_tag_scene ?? this.autoTagScene,
        };
        const [updatedPhotos, clusters, telemetry] = await invoke<
          [PhotoGroup[], SubjectCluster[], InferenceTelemetry]
        >("detect_similarity_and_duplicates", {
          photos: this.groups,
          config: mergedConfig,
        });
        this.groups = updatedPhotos;
        this.subjectClusters = clusters;
        if (telemetry) {
          this.lastInferenceTelemetry = telemetry;
        }
        return clusters;
      } catch (err) {
        console.error("相似度分析与去重失败:", err);
        throw err;
      } finally {
        this.isAnalyzingSimilarity = false;
      }
    },

    /// 基于商业合规 YuNet + SFace (Apache 2.0) 进行本地人脸检测与跨照片人物聚类
    async clusterPersons(threshold = 0.50) {
      if (this.groups.length === 0) return [];
      this.isClusteringPersons = true;
      try {
        const [updatedPhotos, clusters, telemetry] = await invoke<
          [PhotoGroup[], PersonCluster[], InferenceTelemetry]
        >("cluster_faces_by_person", {
          photos: this.groups,
          threshold,
          computeBackend: this.selectedComputeBackend,
        });
        this.groups = updatedPhotos;
        this.personClusters = clusters;
        this.filter.selected_person_id = null;
        if (this.currentFolderPath) {
          await this.loadPersonAliases(this.currentFolderPath);
        }
        if (telemetry) {
          this.lastInferenceTelemetry = telemetry;
        }
        return clusters;
      } catch (err) {
        console.error("人物识别聚类失败:", err);
        throw err;
      } finally {
        this.isClusteringPersons = false;
      }
    },

    /// 切换按人物过滤视图（再次点击同一人物取消筛选）
    togglePersonFilter(personId: string | null) {
      if (personId === null || this.filter.selected_person_id === personId) {
        this.filter.selected_person_id = null;
      } else {
        this.filter.selected_person_id = personId;
      }
    },

    showToast(msg: string) {
      this.toastMessage = msg;
      setTimeout(() => {
        if (this.toastMessage === msg) {
          this.toastMessage = "";
        }
      }, 2200);
    },

    pushUndoEntry(
      label: string,
      items: {
        id: string;
        before: { flag: FlagStatus; rating: number; color_label: ColorLabel };
        after: { flag: FlagStatus; rating: number; color_label: ColorLabel };
      }[]
    ) {
      if (items.length === 0) return;
      this.undoStack.push({ label, items });
      if (this.undoStack.length > 50) {
        this.undoStack.shift();
      }
      this.redoStack = [];
    },

    async applySnapshotBatch(
      items: { id: string; state: { flag: FlagStatus; rating: number; color_label: ColorLabel } }[]
    ) {
      const records: [string, string, string, number, FlagStatus, ColorLabel][] = [];
      for (const entry of items) {
        const photo = this.groups.find((g) => g.id === entry.id);
        if (!photo) continue;
        photo.flag = entry.state.flag;
        photo.rating = entry.state.rating;
        photo.color_label = entry.state.color_label;
        const sig = `${photo.folder_path.replace(/\\/g, "/")}:${photo.base_name.toUpperCase()}`;
        records.push([sig, photo.base_name, photo.folder_path, photo.rating, photo.flag, photo.color_label]);
      }
      if (records.length > 0) {
        try {
          await invoke("batch_update_photo_status", { records });
        } catch (err) {
          console.error("批量同步状态失败:", err);
        }
      }
      this.ensureValidSelection();
    },

    async undo() {
      const entry = this.undoStack.pop();
      if (!entry) {
        this.showToast("没有可撤销的操作");
        return;
      }
      await this.applySnapshotBatch(entry.items.map((it) => ({ id: it.id, state: it.before })));
      this.redoStack.push(entry);
      this.showToast(`已撤销: ${entry.label}`);
    },

    async redo() {
      const entry = this.redoStack.pop();
      if (!entry) {
        this.showToast("没有可重做的操作");
        return;
      }
      await this.applySnapshotBatch(entry.items.map((it) => ({ id: it.id, state: it.after })));
      this.undoStack.push(entry);
      this.showToast(`已重做: ${entry.label}`);
    },

    selectPhotoWithModifiers(index: number, opts: { ctrlKey?: boolean; shiftKey?: boolean } = {}) {
      const list = this.filteredGroups;
      if (index < 0 || index >= list.length) return;
      const target = list[index];
      if (!target) return;

      if (opts.shiftKey && this.lastAnchorIndex !== null) {
        const start = Math.min(this.lastAnchorIndex, index);
        const end = Math.max(this.lastAnchorIndex, index);
        const rangeIds = list.slice(start, end + 1).map((g) => g.id);
        this.selectedIds = rangeIds;
        this.selectedIndex = index;
      } else if (opts.ctrlKey) {
        const exists = this.selectedIds.includes(target.id);
        if (exists) {
          this.selectedIds = this.selectedIds.filter((id) => id !== target.id);
        } else {
          this.selectedIds = [...this.selectedIds, target.id];
        }
        this.selectedIndex = index;
        this.lastAnchorIndex = index;
      } else {
        this.selectedIds = [target.id];
        this.selectedIndex = index;
        this.lastAnchorIndex = index;
      }
    },

    selectAllFiltered() {
      this.selectedIds = this.filteredGroups.map((g) => g.id);
      if (this.filteredGroups.length > 0) {
        this.lastAnchorIndex = 0;
        this.showToast(`已选中 ${this.selectedIds.length} 张照片`);
      }
    },

    clearMultiSelection() {
      const cur = this.currentPhoto;
      this.selectedIds = cur ? [cur.id] : [];
    },

    async batchSetFlagForIds(ids: string[], flag: FlagStatus, label: string) {
      const idSet = new Set(ids);
      const targets = this.groups.filter((g) => idSet.has(g.id));
      if (targets.length === 0) return 0;
      const undoItems = targets.map((p) => ({
        id: p.id,
        before: { flag: p.flag, rating: p.rating, color_label: p.color_label },
        after: { flag, rating: p.rating, color_label: p.color_label },
      }));
      this.pushUndoEntry(label, undoItems);
      await this.applySnapshotBatch(undoItems.map((it) => ({ id: it.id, state: it.after })));
      return targets.length;
    },

    async batchSetFlag(flag: FlagStatus) {
      const count = await this.batchSetFlagForIds(
        this.selectedIds,
        flag,
        `批量标记 (${this.selectedIds.length} 张)`
      );
      if (count > 0) {
        this.showToast(`已批量标记 ${count} 张`);
      }
    },

    /// 整组留用 / 整组淘汰 (支持 Ctrl+Z 撤销)
    async setFlagForSection(key: string, flag: FlagStatus) {
      const section = this.gridSections.find((s) => s.key === key);
      if (!section || section.memberIds.length === 0) return;
      const actionLabel = flag === 1 ? "整组留用" : flag === -1 ? "整组淘汰" : "整组取消标记";
      const count = await this.batchSetFlagForIds(
        section.memberIds,
        flag,
        `${actionLabel} (${section.memberIds.length} 张)`
      );
      if (count > 0) {
        this.showToast(`${actionLabel} ${count} 张`);
      }
    },

    /// 分区内留优汰次: 保留最佳帧 (Pick)，其余淘汰 (Reject)，支持 Ctrl+Z 撤销
    async pickBestInSection(key: string) {
      const section = this.gridSections.find((s) => s.key === key);
      if (!section || section.memberIds.length === 0) return;
      const byId = new Map(this.groups.map((g) => [g.id, g]));
      const memberPhotos = section.memberIds
        .map((id) => byId.get(id))
        .filter((p): p is PhotoGroup => Boolean(p));
      if (memberPhotos.length === 0) return;

      let bestPhoto: PhotoGroup | null =
        memberPhotos.find((p) => p.is_burst_best || p.is_subject_best) || null;
      if (!bestPhoto) {
        let bestScore = -Infinity;
        let hasScore = false;
        for (const p of memberPhotos) {
          const sc = p.neural_score ?? p.sharpness_score;
          if (sc != null) {
            hasScore = true;
            if (sc > bestScore) {
              bestScore = sc;
              bestPhoto = p;
            }
          }
        }
        if (!hasScore) bestPhoto = null;
      }
      if (!bestPhoto) {
        let bestRating = -1;
        for (const p of memberPhotos) {
          const r = p.rating || 0;
          if (r > bestRating) {
            bestRating = r;
            bestPhoto = p;
          }
        }
      }
      if (!bestPhoto) bestPhoto = memberPhotos[0];

      const undoItems = memberPhotos.map((p) => ({
        id: p.id,
        before: { flag: p.flag, rating: p.rating, color_label: p.color_label },
        after: {
          flag: (p.id === bestPhoto!.id ? 1 : -1) as FlagStatus,
          rating: p.rating,
          color_label: p.color_label,
        },
      }));
      this.pushUndoEntry(`留优汰次 (${memberPhotos.length} 张)`, undoItems);
      await this.applySnapshotBatch(undoItems.map((it) => ({ id: it.id, state: it.after })));
      this.showToast(`已留优 ${bestPhoto.base_name}，其余 ${memberPhotos.length - 1} 张标记为淘汰`);
    },

    async batchSetRating(rating: number) {
      const targets = this.groups.filter((g) => this.selectedIds.includes(g.id));
      if (targets.length === 0) return;
      const undoItems = targets.map((p) => ({
        id: p.id,
        before: { flag: p.flag, rating: p.rating, color_label: p.color_label },
        after: { flag: p.flag, rating, color_label: p.color_label },
      }));
      this.pushUndoEntry(`批量评 ${rating} 星 (${targets.length} 张)`, undoItems);
      await this.applySnapshotBatch(undoItems.map((it) => ({ id: it.id, state: it.after })));
      this.showToast(`已批量评为 ${rating} 星 (${targets.length} 张)`);
    },

    async batchSetColorLabel(color: ColorLabel) {
      const targets = this.groups.filter((g) => this.selectedIds.includes(g.id));
      if (targets.length === 0) return;
      const undoItems = targets.map((p) => ({
        id: p.id,
        before: { flag: p.flag, rating: p.rating, color_label: p.color_label },
        after: { flag: p.flag, rating: p.rating, color_label: color },
      }));
      this.pushUndoEntry(`批量色标 (${targets.length} 张)`, undoItems);
      await this.applySnapshotBatch(undoItems.map((it) => ({ id: it.id, state: it.after })));
      this.showToast(`已批量设置色标 (${targets.length} 张)`);
    },

    getPhotoRotation(photoId: string | undefined): number {
      if (!photoId) return 0;
      return this.rotationMap[photoId] || 0;
    },

    rotateCurrentPhoto(deltaDeg: 90 | -90) {
      const photo = this.currentPhoto;
      if (!photo) return;
      const cur = this.rotationMap[photo.id] || 0;
      const next = ((cur + deltaDeg) % 360 + 360) % 360;
      this.rotationMap = { ...this.rotationMap, [photo.id]: next };
    },

    async trashRejectedPhotos(): Promise<TrashSummary> {
      const rejected = this.groups.filter((g) => g.flag === -1);
      if (rejected.length === 0) {
        return { movedPhotos: 0, movedFiles: 0, freedBytes: 0, errors: [] };
      }
      const summary = await invoke<TrashSummary>("move_photos_to_trash", { photos: rejected });
      const rejectedIds = new Set(rejected.map((g) => g.id));
      this.groups = this.groups.filter((g) => !rejectedIds.has(g.id));
      this.selectedIds = this.selectedIds.filter((id) => !rejectedIds.has(id));
      this.ensureValidSelection();
      this.showToast(`已将 ${summary.movedPhotos} 组 (${summary.movedFiles} 个文件) 移入回收站`);
      return summary;
    },

    async loadExternalEditor() {
      try {
        this.externalEditorPath = await invoke<string | null>("get_external_editor");
      } catch (err) {
        console.error("读取外部编辑器失败:", err);
      }
    },

    async saveExternalEditor(editorPath: string | null) {
      await invoke("set_external_editor", { editorPath });
      this.externalEditorPath = editorPath && editorPath.trim() ? editorPath.trim() : null;
    },

    async revealInFileManager(path: string) {
      await invoke("reveal_in_file_manager", { path });
    },

    async openInExternalEditor(path: string) {
      await invoke("open_in_external_editor", { path });
    },

    async loadPersonAliases(folderPath: string) {
      try {
        this.personAliases = await invoke<Record<string, string>>("get_person_aliases", { folderPath });
      } catch (err) {
        console.error("读取人物别名失败:", err);
      }
    },

    async savePersonAlias(personId: string, alias: string) {
      if (!this.currentFolderPath) return;
      this.personAliases = await invoke<Record<string, string>>("set_person_alias", {
        folderPath: this.currentFolderPath,
        personId,
        alias,
      });
    },

    /// 核心暗房高能动作：保留组内最佳帧 (Pick: 1)，并自动将组内其余所有候选过渡帧标记为淘汰 (Reject: -1)
    async pickBestAndRejectRest(groupId: string) {
      const memberPhotos = this.groups.filter(
        (g) => g.burst_group_id === groupId || g.subject_group_id === groupId
      );
      if (memberPhotos.length === 0) return;

      const bestPhoto =
        memberPhotos.find((p) => p.is_burst_best || p.is_subject_best) || memberPhotos[0];

      const undoItems = memberPhotos.map((p) => ({
        id: p.id,
        before: { flag: p.flag, rating: p.rating, color_label: p.color_label },
        after: { flag: (p.id === bestPhoto.id ? 1 : -1) as FlagStatus, rating: p.rating, color_label: p.color_label },
      }));
      this.pushUndoEntry(`留优汰次 (${memberPhotos.length} 张)`, undoItems);

      const records: [string, string, string, number, FlagStatus, ColorLabel][] = [];
      for (const p of memberPhotos) {
        const flag: FlagStatus = p.id === bestPhoto.id ? 1 : -1;
        p.flag = flag;
        const sig = `${p.folder_path.replace(/\\/g, "/")}:${p.base_name.toUpperCase()}`;
        records.push([sig, p.base_name, p.folder_path, p.rating, flag, p.color_label]);
      }

      try {
        await invoke("batch_update_photo_status", { records });
      } catch (err) {
        console.error("批量更新组内打标失败:", err);
      }
    },

    /// 一键筛出所有最佳照片：若尚未聚类则自动执行连拍聚合+同主体分析，然后对全部聚类组批量留优汰次（支持 Ctrl+Z 一键撤销）
    async selectAllBestPhotos(opts: { autoAnalyze?: boolean; switchToBestView?: boolean } = {}) {
      if (this.groups.length === 0) {
        this.showToast("当前目录没有照片");
        return;
      }
      if (this.isPickingAllBest) return;
      this.isPickingAllBest = true;
      try {
        const hasCluster = this.groups.some((g) => Boolean(g.burst_group_id || g.subject_group_id));
        if (!hasCluster && opts.autoAnalyze !== false) {
          this.showToast("正在自动分析连拍与同主体分组...");
          try {
            await this.clusterBursts({
              threshold_ms: 500,
              min_burst_count: 2,
              auto_flag_best: false,
            });
          } catch (err) {
            console.error("自动连拍聚合失败:", err);
          }
          try {
            await this.detectSimilarityAndDuplicates({
              auto_flag_best: false,
              auto_reject_duplicates: false,
            });
          } catch (err) {
            console.error("自动同主体分析失败:", err);
          }
        }

        const clusterMap = new Map<string, PhotoGroup[]>();
        for (const p of this.groups) {
          const gid = p.burst_group_id || p.subject_group_id;
          if (!gid) continue;
          let bucket = clusterMap.get(gid);
          if (!bucket) {
            bucket = [];
            clusterMap.set(gid, bucket);
          }
          bucket.push(p);
        }

        const undoItems: {
          id: string;
          before: { flag: FlagStatus; rating: number; color_label: ColorLabel };
          after: { flag: FlagStatus; rating: number; color_label: ColorLabel };
        }[] = [];

        let groupCount = 0;
        let pickedCount = 0;
        let rejectedCount = 0;

        for (const members of clusterMap.values()) {
          if (members.length <= 1) continue;
          groupCount++;

          let bestPhoto: PhotoGroup | null =
            members.find((p) => p.is_burst_best || p.is_subject_best) || null;
          if (!bestPhoto) {
            let bestScore = -Infinity;
            let hasScore = false;
            for (const p of members) {
              const sc = p.neural_score ?? p.sharpness_score;
              if (sc != null) {
                hasScore = true;
                if (sc > bestScore) {
                  bestScore = sc;
                  bestPhoto = p;
                }
              }
            }
            if (!hasScore) bestPhoto = null;
          }
          if (!bestPhoto) {
            let bestRating = -1;
            for (const p of members) {
              const r = p.rating || 0;
              if (r > bestRating) {
                bestRating = r;
                bestPhoto = p;
              }
            }
          }
          if (!bestPhoto) bestPhoto = members[0];

          for (const p of members) {
            const nextFlag: FlagStatus = p.id === bestPhoto.id ? 1 : -1;
            if (nextFlag === 1) pickedCount++;
            else rejectedCount++;
            undoItems.push({
              id: p.id,
              before: { flag: p.flag, rating: p.rating, color_label: p.color_label },
              after: { flag: nextFlag, rating: p.rating, color_label: p.color_label },
            });
          }
        }

        if (groupCount === 0) {
          this.showToast("未检测到连拍或同主体分组，无法自动筛出最佳照片");
          return;
        }

        this.pushUndoEntry(`一键筛出最佳 (${groupCount} 组)`, undoItems);
        await this.applySnapshotBatch(undoItems.map((it) => ({ id: it.id, state: it.after })));

        if (opts.switchToBestView !== false) {
          this.filter.smart_collection = this.smartCounts.best > 0 ? "best" : "picked";
        }
        this.ensureValidSelection();
        this.showToast(`已从 ${groupCount} 组筛出 ${pickedCount} 张最佳，淘汰 ${rejectedCount} 张（Ctrl+Z 可撤销）`);
      } finally {
        this.isPickingAllBest = false;
      }
    },

    // =========================================================================
    // 本地网络设备 / NAS (SMB / UNC / 挂载目录 / 局域网自动发现)
    // =========================================================================

    openNetworkModal(device: NetworkDevice | null = null) {
      this.editingNetworkDevice = device;
      this.networkModalOpen = true;
    },

    closeNetworkModal() {
      this.networkModalOpen = false;
      this.editingNetworkDevice = null;
    },

    async loadNetworkDevices() {
      try {
        this.networkDevices = await invoke<NetworkDevice[]>("list_network_devices");
      } catch (err) {
        console.error("读取网络设备列表失败:", err);
      }
    },

    async getLocalSubnet(): Promise<LocalSubnetInfo> {
      return await invoke<LocalSubnetInfo>("get_local_subnet");
    },

    async discoverNasDevices(subnetPrefix?: string): Promise<DiscoveredNas[]> {
      this.isDiscoveringNas = true;
      try {
        const list = await invoke<DiscoveredNas[]>("discover_lan_nas_devices", {
          subnetPrefix: subnetPrefix?.trim() || null,
        });
        this.discoveredNas = list;
        return list;
      } finally {
        this.isDiscoveringNas = false;
      }
    },

    async listNetworkShares(host: string): Promise<NetworkShareInfo[]> {
      return await invoke<NetworkShareInfo[]>("list_network_shares", { host });
    },

    async saveNetworkDevice(input: SaveNetworkDeviceInput): Promise<NetworkDevice> {
      const saved = await invoke<NetworkDevice>("save_network_device", { input });
      await this.loadNetworkDevices();
      return saved;
    },

    async deleteNetworkDevice(deviceId: string) {
      this.networkDevices = await invoke<NetworkDevice[]>("delete_network_device", { deviceId });
      this.showToast("已移除网络设备");
    },

    async testNetworkConnection(payload: {
      deviceId?: string | null;
      host: string;
      share?: string | null;
      customPath?: string | null;
      username?: string | null;
      password?: string | null;
    }): Promise<NetworkConnectionResult> {
      return await invoke<NetworkConnectionResult>("connect_network_device", {
        deviceId: payload.deviceId || null,
        host: payload.host,
        share: payload.share || null,
        customPath: payload.customPath || null,
        username: payload.username || null,
        password: payload.password || null,
      });
    },

    async connectAndOpenNetworkDevice(device: NetworkDevice) {
      try {
        this.showToast(`正在连接 ${device.name}...`);
        const res = await this.testNetworkConnection({
          deviceId: device.id,
          host: device.host,
          share: device.share,
          customPath: device.path,
          username: device.username,
        });
        if (!res.ok || !res.accessible) {
          this.showToast(res.message || "无法访问该网络设备");
          this.openNetworkModal(device);
          return;
        }
        await this.loadNetworkDevices();
        await this.loadFolder(res.path);
        this.showToast(`已连接: ${device.name}`);
      } catch (err) {
        this.showToast(`连接失败: ${String(err)}`);
        this.openNetworkModal(device);
      }
    },
  },
});
