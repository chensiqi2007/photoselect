import { FaceLandmarker, FilesetResolver, type NormalizedLandmark } from "@mediapipe/tasks-vision";
import { invoke } from "@tauri-apps/api/core";
import type { DetectedEye, DetectedFace, EyeDetectionResult } from "../types/eye";
import type { InferenceTelemetry } from "../types/photo";

interface EyePatchInput {
  id: string;
  cropDataUrl: string;
  isOpen: boolean;
  fallbackSharpness: number;
}

interface EyeNeuralScore {
  id: string;
  sharpness: number;
  sharpnessLabel: "sharp" | "good" | "soft";
  diagnosis: string;
  isOpen?: boolean;
  opennessRatio?: number;
  modelTier?: string;
}

interface EyeFocusBatchResponse {
  scores: EyeNeuralScore[];
  telemetry: InferenceTelemetry;
}

interface YunetFaceDetection {
  id: number;
  centerX: number;
  centerY: number;
  boxX: number;
  boxY: number;
  boxWidth: number;
  boxHeight: number;
  faceCropDataUrl: string;
  rightEyeX: number;
  rightEyeY: number;
  rightEyeCropDataUrl: string;
  rightEyeSharpness: number;
  rightEyeLabel: "sharp" | "good" | "soft";
  rightEyeDiagnosis: string;
  leftEyeX: number;
  leftEyeY: number;
  leftEyeCropDataUrl: string;
  leftEyeSharpness: number;
  leftEyeLabel: "sharp" | "good" | "soft";
  leftEyeDiagnosis: string;
  rightEyeOpen?: boolean;
  leftEyeOpen?: boolean;
  rightEyeOpenness?: number;
  leftEyeOpenness?: number;
  eyeModelTier?: string;
  eyeBoxSize?: number;
  score: number;
}

const cache = new Map<string, EyeDetectionResult>();
let enginePromise: Promise<FaceLandmarker> | null = null;

async function getEngine(): Promise<FaceLandmarker> {
  if (!enginePromise) {
    enginePromise = (async () => {
      const files = await FilesetResolver.forVisionTasks("/vision");
      const options = {
        runningMode: "IMAGE" as const,
        numFaces: 12,
        minFaceDetectionConfidence: 0.30,
        minFacePresenceConfidence: 0.30,
        outputFaceBlendshapes: true,
      };
      try {
        return await FaceLandmarker.createFromOptions(files, {
          ...options,
          baseOptions: { modelAssetPath: "/models/face_landmarker.task", delegate: "GPU" },
        });
      } catch {
        return FaceLandmarker.createFromOptions(files, {
          ...options,
          baseOptions: { modelAssetPath: "/models/face_landmarker.task", delegate: "CPU" },
        });
      }
    })().catch((error) => {
      enginePromise = null;
      throw error;
    });
  }
  return enginePromise;
}

export function clearEyeDetectionCache() {
  cache.clear();
}

function cropNativeEye(img: HTMLImageElement, x: number, y: number, size: number) {
  const side = Math.max(1, Math.min(Math.round(size), img.naturalWidth, img.naturalHeight));
  const box = {
    x: Math.max(0, Math.min(img.naturalWidth - side, Math.round(x - side / 2))),
    y: Math.max(0, Math.min(img.naturalHeight - side, Math.round(y - side / 2))),
    width: side,
    height: side,
  };
  const canvas = document.createElement("canvas");
  // Preserve 100% native pixels without upscaling small eyes or inventing artificial sharpness.
  canvas.width = canvas.height = side;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  if (!ctx) throw new Error("Canvas image analysis is unavailable");
  ctx.drawImage(img, box.x, box.y, side, side, 0, 0, side, side);
  const { data } = ctx.getImageData(0, 0, side, side);
  const gray = (i: number) => data[i * 4] * 0.299 + data[i * 4 + 1] * 0.587 + data[i * 4 + 2] * 0.114;
  let sum = 0;
  let square = 0;
  let count = 0;
  for (let row = 1; row < side - 1; row++) {
    for (let col = 1; col < side - 1; col++) {
      const i = row * side + col;
      const lap = gray(i - 1) + gray(i + 1) + gray(i - side) + gray(i + side) - 4 * gray(i);
      sum += lap;
      square += lap * lap;
      count++;
    }
  }
  const score = count
    ? Math.round(Math.min(100, Math.sqrt(Math.max(0, square / count - (sum / count) ** 2)) * 2))
    : 0;
  // Lossless PNG preserves 1-2px iris/eyelash micro-contrast for Rust EyeMicroFocusNet v2.1
  return { box, score, url: canvas.toDataURL("image/png") };
}

function eyeFromLandmarks(
  img: HTMLImageElement,
  points: NormalizedLandmark[],
  indices: number[],
  irisIndex: number,
  type: "left" | "right",
  blink?: number
): DetectedEye | null {
  const p = indices.map((i) => points[i]);
  if (p.some((v) => !v || !Number.isFinite(v.x) || !Number.isFinite(v.y) || v.x < 0 || v.x > 1 || v.y < 0 || v.y > 1)) {
    return null;
  }
  const distance = (a: NormalizedLandmark, b: NormalizedLandmark) =>
    Math.hypot((a.x - b.x) * img.naturalWidth, (a.y - b.y) * img.naturalHeight);
  const width = distance(p[0], p[3]);
  // Reject sub-14px tiny eyes whose native pixels carry insufficient iris/eyelash structure
  if (width < 14) return null;

  const ear = (distance(p[1], p[5]) + distance(p[2], p[4])) / (2 * width);
  const midX = (p[0].x + p[3].x) / 2;
  const midY = (p[0].y + p[3].y) / 2;

  // Prefer MediaPipe iris center landmark (473 left / 468 right) when valid & inside eye span
  const iris = points[irisIndex];
  const useIris =
    iris &&
    Number.isFinite(iris.x) &&
    Number.isFinite(iris.y) &&
    iris.x >= 0 &&
    iris.x <= 1 &&
    iris.y >= 0 &&
    iris.y <= 1 &&
    distance(iris, { x: midX, y: midY, z: 0, visibility: 1 }) <= width * 0.45;
  const cx = useIris ? iris.x : midX;
  const cy = useIris ? iris.y : midY;

  // Match EyeMicroFocusNet v2.1 training crop ratio (~1.65x eye width, clamped 40..200px)
  const cropSide = Math.min(200, Math.max(40, width * 1.65));
  const patch = cropNativeEye(img, cx * img.naturalWidth, cy * img.naturalHeight, cropSide);

  // Fuse blendshape blink probability + geometric EAR to avoid false blink warnings on smiling eyes
  let isOpen: boolean;
  let opennessRatio: number;
  if (blink !== undefined && Number.isFinite(blink)) {
    const isClearlyClosed = blink >= 0.62 || (blink >= 0.45 && ear < 0.15) || ear < 0.11;
    isOpen = !isClearlyClosed;
    opennessRatio = Math.max(0, Math.min(1, 0.65 * (1 - blink) + 0.35 * Math.min(1, ear / 0.28)));
  } else {
    isOpen = ear >= 0.16;
    opennessRatio = Math.max(0, Math.min(1, ear / 0.28));
  }

  return {
    type,
    x: cx,
    y: cy,
    box: patch.box,
    sharpness: patch.score,
    sharpnessLabel: patch.score >= 75 ? "sharp" : patch.score >= 50 ? "good" : "soft",
    isOpen,
    opennessRatio,
    cropDataUrl: patch.url,
  };
}

function buildFaceFromLandmarks(
  img: HTMLImageElement,
  points: NormalizedLandmark[],
  categories: Array<{ categoryName: string; score: number }>,
  faceId: number
): DetectedFace | null {
  const blink = (name: string) => categories.find((c) => c.categoryName === name)?.score;
  const leftEye = eyeFromLandmarks(img, points, [362, 385, 387, 263, 373, 380], 473, "left", blink("eyeBlinkLeft"));
  const rightEye = eyeFromLandmarks(img, points, [33, 160, 158, 133, 153, 144], 468, "right", blink("eyeBlinkRight"));
  const eyes = [leftEye, rightEye].filter((v): v is DetectedEye => v !== null);
  if (!eyes.length) return null;

  const xs = points.map((p) => p.x);
  const ys = points.map((p) => p.y);
  const x = Math.max(0, Math.min(...xs)) * img.naturalWidth;
  const y = Math.max(0, Math.min(...ys)) * img.naturalHeight;
  const width = Math.max(1, Math.min(img.naturalWidth - x, Math.max(...xs) * img.naturalWidth - x));
  const height = Math.max(1, Math.min(img.naturalHeight - y, Math.max(...ys) * img.naturalHeight - y));

  const thumb = document.createElement("canvas");
  thumb.width = thumb.height = 120;
  thumb.getContext("2d")?.drawImage(img, x, y, width, height, 0, 0, 120, 120);

  return {
    id: faceId,
    centerX: (x + width / 2) / img.naturalWidth,
    centerY: (y + height / 2) / img.naturalHeight,
    box: { x, y, width, height },
    faceCropDataUrl: thumb.toDataURL("image/jpeg", 0.85),
    leftEye,
    rightEye,
    primaryEye: eyes.reduce((a, b) => (a.sharpness >= b.sharpness ? a : b)),
    overallScore: Math.round(eyes.reduce((sum, e) => sum + e.sharpness, 0) / eyes.length),
    isBlinking: eyes.some((e) => !e.isOpen),
  };
}

function boxIoU(
  a: { x: number; y: number; width: number; height: number },
  b: { x: number; y: number; width: number; height: number }
): number {
  const ix1 = Math.max(a.x, b.x);
  const iy1 = Math.max(a.y, b.y);
  const ix2 = Math.min(a.x + a.width, b.x + b.width);
  const iy2 = Math.min(a.y + a.height, b.y + b.height);
  const inter = Math.max(0, ix2 - ix1) * Math.max(0, iy2 - iy1);
  if (inter <= 0) return 0;
  const union = a.width * a.height + b.width * b.height - inter;
  return union > 0 ? inter / union : 0;
}

/**
 * Coarse-to-Fine 2nd Stage: Zoom into a YuNet-detected distant/small face region from full-res pixels
 * and run MediaPipe FaceLandmarker on a 320x320 crop to recover full 478 iris landmarks + blink blendshapes.
 */
function refineYunetFaceWithMediaPipe(
  engine: FaceLandmarker,
  img: HTMLImageElement,
  yf: YunetFaceDetection,
  faceId: number
): DetectedFace | null {
  const imgW = img.naturalWidth;
  const imgH = img.naturalHeight;
  const cx = yf.centerX * imgW;
  const cy = yf.centerY * imgH;
  const span = Math.max(yf.boxWidth, yf.boxHeight) * 2.1;
  const roiSize = Math.max(96, Math.min(Math.round(span), Math.min(imgW, imgH)));
  const roiX = Math.max(0, Math.min(imgW - roiSize, Math.round(cx - roiSize / 2)));
  const roiY = Math.max(0, Math.min(imgH - roiSize, Math.round(cy - roiSize / 2)));

  const cropCanvas = document.createElement("canvas");
  cropCanvas.width = cropCanvas.height = 320;
  const ctx = cropCanvas.getContext("2d");
  if (!ctx) return null;
  ctx.drawImage(img, roiX, roiY, roiSize, roiSize, 0, 0, 320, 320);

  const subDetected = engine.detect(cropCanvas);
  if (!subDetected.faceLandmarks.length) return null;

  // Pick the detected face closest to the center of our zoomed ROI
  let bestIdx = 0;
  let bestDist = Infinity;
  subDetected.faceLandmarks.forEach((pts, idx) => {
    const nose = pts[1] ?? pts[0];
    if (!nose) return;
    const d = Math.hypot(nose.x - 0.5, nose.y - 0.5);
    if (d < bestDist) {
      bestDist = d;
      bestIdx = idx;
    }
  });

  // Remap ROI-normalized landmarks back to full-image normalized coordinates
  const remapped: NormalizedLandmark[] = subDetected.faceLandmarks[bestIdx].map((p) => ({
    ...p,
    x: (roiX + p.x * roiSize) / imgW,
    y: (roiY + p.y * roiSize) / imgH,
  }));
  const categories = subDetected.faceBlendshapes[bestIdx]?.categories ?? [];
  return buildFaceFromLandmarks(img, remapped, categories, faceId);
}

export async function detectEyesInImage(
  img: HTMLImageElement,
  photoId: string,
  isCurrent: () => boolean = () => true,
  computeBackend: string = "auto",
  rawFilePath?: string | null
): Promise<EyeDetectionResult> {
  if (!isCurrent()) throw new DOMException("Superseded image", "AbortError");
  const key = `${computeBackend}:${photoId}:${img.src}`;
  const cached = cache.get(key);
  if (cached) {
    cache.delete(key);
    cache.set(key, cached);
    return cached;
  }

  const engine = await getEngine();
  if (!isCurrent()) throw new DOMException("Superseded image", "AbortError");
  const start = performance.now();

  // Launch Rust YuNet (960px) in parallel with MediaPipe for zero-overhead coarse-to-fine recall boost
  const yunetPromise: Promise<YunetFaceDetection[]> = rawFilePath
    ? invoke<YunetFaceDetection[]>("detect_faces_yunet", {
        path: rawFilePath,
        computeBackend,
      }).catch((err) => {
        console.debug("YuNet 协同检测跳过:", err);
        return [];
      })
    : Promise.resolve([]);

  // Stage 1: Full-frame MediaPipe FaceLandmarker (up to 1920px, 12 faces)
  const canvas = document.createElement("canvas");
  const scale = Math.min(1, 1920 / Math.max(img.naturalWidth, img.naturalHeight));
  canvas.width = Math.max(1, Math.round(img.naturalWidth * scale));
  canvas.height = Math.max(1, Math.round(img.naturalHeight * scale));
  const context = canvas.getContext("2d");
  if (!context) throw new Error("Canvas image analysis is unavailable");
  context.drawImage(img, 0, 0, canvas.width, canvas.height);

  const detected = engine.detect(canvas);
  const faces: DetectedFace[] = [];
  const neuralScoredIds = new Set<string>();

  detected.faceLandmarks.forEach((points, i) => {
    const categories = detected.faceBlendshapes[i]?.categories ?? [];
    const face = buildFaceFromLandmarks(img, points, categories, faces.length + 1);
    if (face) faces.push(face);
  });

  // Stage 2: Merge any faces missed by Stage 1 MediaPipe using Rust YuNet (distant/group/hat/backlit)
  const yunetFaces = await yunetPromise;
  if (!isCurrent()) throw new DOMException("Superseded image", "AbortError");

  let usedYunetSupplement = false;
  for (const yf of yunetFaces) {
    // Convert YuNet box into current img pixel space via normalized coordinates
    const yfBox = {
      x: (yf.centerX - yf.boxWidth / (2 * Math.max(1, img.naturalWidth))) * img.naturalWidth,
      y: (yf.centerY - yf.boxHeight / (2 * Math.max(1, img.naturalHeight))) * img.naturalHeight,
      width: yf.boxWidth,
      height: yf.boxHeight,
    };
    const alreadyCovered = faces.some((existing) => {
      const centerDist = Math.hypot(
        (existing.centerX - yf.centerX) * img.naturalWidth,
        (existing.centerY - yf.centerY) * img.naturalHeight
      );
      const minSpan = Math.min(existing.box.width, existing.box.height, yf.boxWidth, yf.boxHeight);
      return boxIoU(existing.box, yfBox) > 0.25 || centerDist < Math.max(24, minSpan * 0.55);
    });
    if (alreadyCovered) continue;

    usedYunetSupplement = true;
    const nextId = faces.length + 1;

    // Stage 2b: Zoomed MediaPipe refinement on the YuNet crop -> recovers 478 iris landmarks + blink detection!
    const refined = refineYunetFaceWithMediaPipe(engine, img, yf, nextId);
    if (refined) {
      faces.push(refined);
      continue;
    }

    // Stage 2c: Pure YuNet fallback when extreme angle/hat/glasses blocks MediaPipe even on zoomed crop
    const eyeSide = Math.round(yf.eyeBoxSize ?? Math.min(180, Math.max(40, yf.boxWidth * 0.32)));
    const halfEye = eyeSide / 2;
    const leftOpen = yf.leftEyeOpen ?? true;
    const rightOpen = yf.rightEyeOpen ?? true;
    const leftEye: DetectedEye = {
      type: "left",
      x: yf.leftEyeX,
      y: yf.leftEyeY,
      box: {
        x: Math.max(0, Math.round(yf.leftEyeX * img.naturalWidth - halfEye)),
        y: Math.max(0, Math.round(yf.leftEyeY * img.naturalHeight - halfEye)),
        width: eyeSide,
        height: eyeSide,
      },
      sharpness: yf.leftEyeSharpness,
      sharpnessLabel: yf.leftEyeLabel,
      focusDiagnosis: yf.leftEyeDiagnosis,
      isOpen: leftOpen,
      opennessRatio: yf.leftEyeOpenness ?? (leftOpen ? 1 : 0.1),
      cropDataUrl: yf.leftEyeCropDataUrl,
    };
    const rightEye: DetectedEye = {
      type: "right",
      x: yf.rightEyeX,
      y: yf.rightEyeY,
      box: {
        x: Math.max(0, Math.round(yf.rightEyeX * img.naturalWidth - halfEye)),
        y: Math.max(0, Math.round(yf.rightEyeY * img.naturalHeight - halfEye)),
        width: eyeSide,
        height: eyeSide,
      },
      sharpness: yf.rightEyeSharpness,
      sharpnessLabel: yf.rightEyeLabel,
      focusDiagnosis: yf.rightEyeDiagnosis,
      isOpen: rightOpen,
      opennessRatio: yf.rightEyeOpenness ?? (rightOpen ? 1 : 0.1),
      cropDataUrl: yf.rightEyeCropDataUrl,
    };
    neuralScoredIds.add(`${nextId}_left`);
    neuralScoredIds.add(`${nextId}_right`);
    const primaryEye = leftEye.sharpness >= rightEye.sharpness ? leftEye : rightEye;
    faces.push({
      id: nextId,
      centerX: yf.centerX,
      centerY: yf.centerY,
      box: { x: yf.boxX, y: yf.boxY, width: yf.boxWidth, height: yf.boxHeight },
      faceCropDataUrl: yf.faceCropDataUrl,
      leftEye,
      rightEye,
      primaryEye,
      overallScore: Math.round((leftEye.sharpness + rightEye.sharpness) / 2),
      isBlinking: !leftOpen || !rightOpen,
    });
  }

  // Stage 3: Batch-score all MediaPipe-extracted native lossless PNG eye crops with Rust EyeMicroFocusNet v2.1
  let computeDevice: string | undefined;
  let precisionMode: string | undefined;
  if (faces.length > 0 && isCurrent()) {
    const patches: EyePatchInput[] = [];
    faces.forEach((face) => {
      if (face.leftEye && !neuralScoredIds.has(`${face.id}_left`)) {
        patches.push({
          id: `${face.id}_left`,
          cropDataUrl: face.leftEye.cropDataUrl,
          isOpen: face.leftEye.isOpen,
          fallbackSharpness: face.leftEye.sharpness,
        });
      }
      if (face.rightEye && !neuralScoredIds.has(`${face.id}_right`)) {
        patches.push({
          id: `${face.id}_right`,
          cropDataUrl: face.rightEye.cropDataUrl,
          isOpen: face.rightEye.isOpen,
          fallbackSharpness: face.rightEye.sharpness,
        });
      }
    });

    if (patches.length > 0) {
      try {
        const res = await invoke<EyeFocusBatchResponse>("evaluate_eye_focus_neural", {
          patches,
          computeBackend,
        });
        const scoreMap = new Map(res.scores.map((s) => [s.id, s]));
        computeDevice = usedYunetSupplement
          ? `${res.telemetry.deviceName} · YuNet+MediaPipe Hybrid`
          : res.telemetry.deviceName;
        precisionMode = res.telemetry.precisionMode;

        faces.forEach((face) => {
          const applyScore = (eye: DetectedEye | null, keyId: string) => {
            if (!eye) return;
            const s = scoreMap.get(keyId);
            if (s) {
              eye.sharpness = s.sharpness;
              eye.sharpnessLabel = s.sharpnessLabel;
              eye.focusDiagnosis = s.diagnosis;
            }
          };
          applyScore(face.leftEye, `${face.id}_left`);
          applyScore(face.rightEye, `${face.id}_right`);

          const eyes = [face.leftEye, face.rightEye].filter((v): v is DetectedEye => v !== null);
          if (eyes.length > 0) {
            face.primaryEye = eyes.reduce((a, b) => (a.sharpness >= b.sharpness ? a : b));
            face.overallScore = Math.round(eyes.reduce((sum, e) => sum + e.sharpness, 0) / eyes.length);
          }
        });
      } catch (err) {
        console.debug("NPU 人眼对焦大模型评估回退:", err);
      }
    } else if (usedYunetSupplement) {
      computeDevice = "YuNet (640px Tiled MIT) + EyeMicroFocusNet v2.1";
    }
  }

  const result: EyeDetectionResult = {
    photoId,
    photoPath: img.src,
    faces,
    detectionTimeMs: Math.round(performance.now() - start),
    computeDevice,
    precisionMode,
  };
  if (isCurrent()) {
    cache.set(key, result);
    while (cache.size > 24) cache.delete(cache.keys().next().value!);
  }
  return result;
}
