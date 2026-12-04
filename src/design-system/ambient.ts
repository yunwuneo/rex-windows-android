/**
 * Hero dynamic palette extraction (48x48 Canvas sampling with LRU cache & contrast veil calculation).
 * Gracefully falls back to theme accent color when CORS/tainted canvas or missing image occurs.
 */

export interface AmbientPalette {
  ambient: [number, number, number];
  luminanceBL: number;
  isFallback: boolean;
}

const STORAGE_KEY = "rex.ambient.cache.v1";
const MAX_CACHE_ENTRIES = 500;

const memoryCache = new Map<string, AmbientPalette>();

function loadPersistentCache(): Record<string, AmbientPalette> {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as Record<string, AmbientPalette>;
    return parsed && typeof parsed === "object" ? parsed : {};
  } catch {
    return {};
  }
}

function savePersistentEntry(key: string, value: AmbientPalette): void {
  memoryCache.set(key, value);
  try {
    const map = loadPersistentCache();
    map[key] = value;
    const keys = Object.keys(map);
    if (keys.length > MAX_CACHE_ENTRIES) {
      const toRemove = keys.slice(0, keys.length - MAX_CACHE_ENTRIES);
      for (const k of toRemove) {
        delete map[k];
      }
    }
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(map));
  } catch {
    // Ignore quota errors
  }
}

export function getCachedPalette(cacheKey: string): AmbientPalette | null {
  const mem = memoryCache.get(cacheKey);
  if (mem) return mem;
  const persisted = loadPersistentCache()[cacheKey];
  if (persisted) {
    memoryCache.set(cacheKey, persisted);
    return persisted;
  }
  return null;
}

export function getThemeAccentFallbackRgb(): [number, number, number] {
  const isDark = document.documentElement.dataset.theme === "dark";
  return isDark ? [154, 181, 255] : [36, 87, 213];
}

function rgbToHsl(r: number, g: number, b: number): [number, number, number] {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h = 0;
  switch (max) {
    case rn:
      h = (gn - bn) / d + (gn < bn ? 6 : 0);
      break;
    case gn:
      h = (bn - rn) / d + 2;
      break;
    default:
      h = (rn - gn) / d + 4;
      break;
  }
  return [h * 60, s, l];
}

function relativeLuminance(r: number, g: number, b: number): number {
  const toLinear = (c: number) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * toLinear(r) + 0.7152 * toLinear(g) + 0.0722 * toLinear(b);
}

function contrastRatio(l1: number, l2: number): number {
  const hi = Math.max(l1, l2);
  const lo = Math.min(l1, l2);
  return (hi + 0.05) / (lo + 0.05);
}

/**
 * Sample an image into a 48x48 offscreen canvas, bucket into 12 hue x 3 saturation bins,
 * exclude near-black (L < 0.08) and near-white (L > 0.92), and compute bottom-left luminance.
 */
export async function extractPaletteFromImage(
  imageUrl: string | null | undefined,
  cacheKey?: string,
): Promise<AmbientPalette> {
  const fallback: AmbientPalette = {
    ambient: getThemeAccentFallbackRgb(),
    luminanceBL: document.documentElement.dataset.theme === "dark" ? 0.12 : 0.78,
    isFallback: true,
  };

  if (!imageUrl) return fallback;
  const key = cacheKey ?? imageUrl;
  const cached = getCachedPalette(key);
  if (cached) return cached;

  return new Promise<AmbientPalette>((resolve) => {
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.decoding = "async";

    const fail = () => {
      memoryCache.set(key, fallback);
      resolve(fallback);
    };

    img.onerror = fail;
    img.onload = () => {
      try {
        const size = 48;
        const canvas = document.createElement("canvas");
        canvas.width = size;
        canvas.height = size;
        const ctx = canvas.getContext("2d", { willReadFrequently: true });
        if (!ctx) {
          fail();
          return;
        }
        ctx.drawImage(img, 0, 0, size, size);
        const data = ctx.getImageData(0, 0, size, size).data;

        interface Bucket {
          count: number;
          rSum: number;
          gSum: number;
          bSum: number;
          satSum: number;
        }
        const buckets: Bucket[] = Array.from({ length: 36 }, () => ({
          count: 0,
          rSum: 0,
          gSum: 0,
          bSum: 0,
          satSum: 0,
        }));

        let blLumSum = 0;
        let blCount = 0;
        const blMaxX = Math.floor(size * 0.6);
        const blMinY = Math.floor(size * 0.55);

        for (let y = 0; y < size; y++) {
          for (let x = 0; x < size; x++) {
            const idx = (y * size + x) * 4;
            const r = data[idx];
            const g = data[idx + 1];
            const b = data[idx + 2];
            const a = data[idx + 3];
            if (a < 128) continue;

            if (x < blMaxX && y >= blMinY) {
              blLumSum += relativeLuminance(r, g, b);
              blCount++;
            }

            const [h, s, l] = rgbToHsl(r, g, b);
            if (l < 0.08 || l > 0.92) continue;
            const hueBin = Math.min(11, Math.floor(h / 30));
            const satBin = s < 0.33 ? 0 : s < 0.66 ? 1 : 2;
            const bucket = buckets[hueBin * 3 + satBin];
            bucket.count++;
            bucket.rSum += r;
            bucket.gSum += g;
            bucket.bSum += b;
            bucket.satSum += s;
          }
        }

        let bestBucket: Bucket | null = null;
        let bestScore = -1;
        for (const bucket of buckets) {
          if (bucket.count === 0) continue;
          const avgSat = bucket.satSum / bucket.count;
          const score = bucket.count * (0.35 + avgSat * 1.4);
          if (score > bestScore) {
            bestScore = score;
            bestBucket = bucket;
          }
        }

        const luminanceBL =
          blCount > 0 ? blLumSum / blCount : fallback.luminanceBL;

        if (!bestBucket || bestBucket.count === 0) {
          const result: AmbientPalette = {
            ambient: fallback.ambient,
            luminanceBL,
            isFallback: true,
          };
          savePersistentEntry(key, result);
          resolve(result);
          return;
        }

        const result: AmbientPalette = {
          ambient: [
            Math.round(bestBucket.rSum / bestBucket.count),
            Math.round(bestBucket.gSum / bestBucket.count),
            Math.round(bestBucket.bSum / bestBucket.count),
          ],
          luminanceBL,
          isFallback: false,
        };
        savePersistentEntry(key, result);
        resolve(result);
      } catch {
        // SecurityError (tainted canvas) or unexpected error -> graceful fallback
        fail();
      }
    };

    img.src = imageUrl;
  });
}

/**
 * Compute adaptive left-text veil opacity (.70 -> .80 -> .90) and whether a 40% card backdrop
 * is needed to guarantee >= 4.5:1 WCAG AA contrast for Hero text.
 */
export function computeAdaptiveHeroVeil(
  luminanceBL: number,
  isDarkTheme: boolean,
): { veil: number; needsScrimPlate: boolean } {
  const pageLum = isDarkTheme
    ? relativeLuminance(18, 23, 35)
    : relativeLuminance(244, 243, 239);
  const textLum = isDarkTheme
    ? relativeLuminance(242, 245, 250)
    : relativeLuminance(28, 36, 51);

  for (const veil of [0.7, 0.8, 0.9]) {
    // Approximate composited luminance with vertical + horizontal veil
    const effectiveAlpha = Math.min(1, 0.35 + veil * 0.65);
    const compositedLum =
      luminanceBL * (1 - effectiveAlpha) + pageLum * effectiveAlpha;
    if (contrastRatio(compositedLum, textLum) >= 4.5) {
      return { veil, needsScrimPlate: false };
    }
  }
  return { veil: 0.9, needsScrimPlate: true };
}
