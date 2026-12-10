<script setup lang="ts">
import { ref, watch, onMounted, nextTick } from "vue";
import { BarChart3 } from "lucide-vue-next";
import { usePhotoStore } from "../../stores/photoStore";
import type { PhotoGroup } from "../../types/photo";

const props = defineProps<{
  photo: PhotoGroup | null;
}>();

const store = usePhotoStore();
const canvasRef = ref<HTMLCanvasElement | null>(null);
const mode = ref<"rgb" | "luma">("rgb");
const highlightClipPct = ref(0);
const shadowClipPct = ref(0);
const isLoading = ref(false);

interface HistogramData {
  r: Uint32Array;
  g: Uint32Array;
  b: Uint32Array;
  luma: Uint32Array;
  maxBin: number;
  highlightPct: number;
  shadowPct: number;
}

const CACHE_LIMIT = 50;
const cache = new Map<string, HistogramData>();
let offscreenCanvas: HTMLCanvasElement | null = null;

function computeHistogramFromImage(img: HTMLImageElement): HistogramData {
  const size = 256;
  if (!offscreenCanvas) {
    offscreenCanvas = document.createElement("canvas");
    offscreenCanvas.width = size;
    offscreenCanvas.height = size;
  }
  const ctx = offscreenCanvas.getContext("2d", { willReadFrequently: true });
  const r = new Uint32Array(256);
  const g = new Uint32Array(256);
  const b = new Uint32Array(256);
  const luma = new Uint32Array(256);

  if (!ctx) {
    return { r, g, b, luma, maxBin: 1, highlightPct: 0, shadowPct: 0 };
  }

  ctx.clearRect(0, 0, size, size);
  ctx.drawImage(img, 0, 0, size, size);
  const pixels = ctx.getImageData(0, 0, size, size).data;
  const totalPixels = size * size;
  let highlights = 0;
  let shadows = 0;

  for (let i = 0; i < pixels.length; i += 4) {
    const rv = pixels[i];
    const gv = pixels[i + 1];
    const bv = pixels[i + 2];
    const lv = Math.min(255, Math.round(0.299 * rv + 0.587 * gv + 0.114 * bv));
    r[rv] += 1;
    g[gv] += 1;
    b[bv] += 1;
    luma[lv] += 1;
    if (lv >= 252) highlights += 1;
    if (lv <= 3) shadows += 1;
  }

  let maxBin = 1;
  for (let i = 2; i < 254; i++) {
    if (r[i] > maxBin) maxBin = r[i];
    if (g[i] > maxBin) maxBin = g[i];
    if (b[i] > maxBin) maxBin = b[i];
    if (luma[i] > maxBin) maxBin = luma[i];
  }

  return {
    r,
    g,
    b,
    luma,
    maxBin,
    highlightPct: Number(((highlights / totalPixels) * 100).toFixed(1)),
    shadowPct: Number(((shadows / totalPixels) * 100).toFixed(1)),
  };
}

function drawHistogram(data: HistogramData | null) {
  const canvas = canvasRef.value;
  if (!canvas) return;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;

  const w = canvas.width;
  const h = canvas.height;
  ctx.clearRect(0, 0, w, h);

  // 背景参考网格 (25% / 50% / 75%)
  ctx.strokeStyle = "rgba(255,255,255,0.06)";
  ctx.lineWidth = 1;
  for (const frac of [0.25, 0.5, 0.75]) {
    const x = Math.round(w * frac) + 0.5;
    ctx.beginPath();
    ctx.moveTo(x, 0);
    ctx.lineTo(x, h);
    ctx.stroke();
  }

  if (!data) return;

  const drawChannel = (bins: Uint32Array, fill: string, stroke: string) => {
    ctx.beginPath();
    ctx.moveTo(0, h);
    for (let i = 0; i < 256; i++) {
      const x = (i / 255) * w;
      const norm = Math.min(1, bins[i] / data.maxBin);
      const y = h - norm * (h - 4);
      ctx.lineTo(x, y);
    }
    ctx.lineTo(w, h);
    ctx.closePath();
    ctx.fillStyle = fill;
    ctx.fill();
    ctx.strokeStyle = stroke;
    ctx.lineWidth = 1;
    ctx.stroke();
  };

  if (mode.value === "rgb") {
    ctx.globalCompositeOperation = "screen";
    drawChannel(data.r, "rgba(255, 69, 58, 0.38)", "rgba(255, 69, 58, 0.85)");
    drawChannel(data.g, "rgba(48, 209, 88, 0.35)", "rgba(48, 209, 88, 0.85)");
    drawChannel(data.b, "rgba(10, 132, 255, 0.38)", "rgba(10, 132, 255, 0.85)");
    ctx.globalCompositeOperation = "source-over";
  }

  // 白色亮度包络线
  ctx.beginPath();
  for (let i = 0; i < 256; i++) {
    const x = (i / 255) * w;
    const norm = Math.min(1, data.luma[i] / data.maxBin);
    const y = h - norm * (h - 4);
    if (i === 0) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  }
  ctx.strokeStyle = mode.value === "luma" ? "rgba(255, 255, 255, 0.9)" : "rgba(255, 255, 255, 0.45)";
  ctx.lineWidth = mode.value === "luma" ? 1.5 : 1;
  ctx.stroke();
}

let activeToken = 0;

async function updateHistogram() {
  const token = ++activeToken;
  const photo = props.photo;
  if (!photo || photo.video_file) {
    highlightClipPct.value = 0;
    shadowClipPct.value = 0;
    await nextTick();
    drawHistogram(null);
    return;
  }

  const url = store.getPreviewUrl(photo);
  if (!url) {
    await nextTick();
    drawHistogram(null);
    return;
  }

  const cacheKey = `${photo.id}:${url}`;
  const cached = cache.get(cacheKey);
  if (cached) {
    highlightClipPct.value = cached.highlightPct;
    shadowClipPct.value = cached.shadowPct;
    await nextTick();
    drawHistogram(cached);
    return;
  }

  isLoading.value = true;
  const img = new Image();
  img.crossOrigin = "anonymous";
  img.onload = async () => {
    if (token !== activeToken) return;
    try {
      const data = computeHistogramFromImage(img);
      if (cache.size >= CACHE_LIMIT) {
        const firstKey = cache.keys().next().value;
        if (firstKey) cache.delete(firstKey);
      }
      cache.set(cacheKey, data);
      highlightClipPct.value = data.highlightPct;
      shadowClipPct.value = data.shadowPct;
      await nextTick();
      drawHistogram(data);
    } catch {
      drawHistogram(null);
    } finally {
      if (token === activeToken) isLoading.value = false;
    }
  };
  img.onerror = () => {
    if (token === activeToken) {
      isLoading.value = false;
      drawHistogram(null);
    }
  };
  img.src = url;
}

watch(() => [props.photo?.id, store.rawPreviewMode], updateHistogram);
watch(mode, () => {
  const photo = props.photo;
  if (!photo) return;
  const url = store.getPreviewUrl(photo);
  const cached = cache.get(`${photo.id}:${url}`);
  drawHistogram(cached || null);
});

onMounted(updateHistogram);
</script>

<template>
  <div class="bg-white/[0.04] p-3 rounded-2xl border border-white/[0.07] space-y-2 shadow-sm">
    <div class="flex items-center justify-between">
      <div class="flex items-center space-x-1.5 text-[11px] font-semibold text-[#8E8E93]">
        <BarChart3 class="w-3.5 h-3.5 text-[#0A84FF]" />
        <span>RGB 直方图</span>
      </div>

      <button
        @click="mode = mode === 'rgb' ? 'luma' : 'rgb'"
        class="px-2 py-0.5 rounded-full text-[10px] font-mono bg-white/[0.06] hover:bg-white/[0.12] text-[#AEAEB2] hover:text-white border border-white/[0.08] transition-colors cursor-pointer"
        title="切换 RGB 叠加 / 仅亮度曲线"
      >
        {{ mode === "rgb" ? "RGB" : "LUMA" }}
      </button>
    </div>

    <div class="relative h-20 w-full rounded-xl bg-black/35 border border-white/[0.06] overflow-hidden">
      <canvas ref="canvasRef" width="256" height="80" class="w-full h-full block"></canvas>
      <div
        v-if="!photo || photo.video_file"
        class="absolute inset-0 flex items-center justify-center text-[10px] text-[#636366]"
      >
        {{ photo?.video_file ? "视频暂不采样直方图" : "暂无图像" }}
      </div>
    </div>

    <div v-if="photo && !photo.video_file" class="flex items-center justify-between text-[10px] font-mono">
      <span
        :class="shadowClipPct >= 2 ? 'text-[#64D2FF] font-semibold' : 'text-[#8E8E93]'"
        title="亮度 <= 3 的死黑像素占比"
      >
        暗部溢出 {{ shadowClipPct }}%
      </span>
      <span
        :class="highlightClipPct >= 1 ? 'text-[#FF453A] font-semibold' : 'text-[#8E8E93]'"
        title="亮度 >= 252 的过曝像素占比"
      >
        高光溢出 {{ highlightClipPct }}%
      </span>
    </div>
  </div>
</template>
