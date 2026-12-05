/**
 * Convert Rust's token-free `rex-img://localhost/...` URI into the Windows WebView2
 * custom-scheme HTTP URL `http://rex-img.localhost/...`.
 *
 * Supports:
 * - `rex-img://localhost/{catalogId}/{itemId}/{type}/{index}[?tag=...]`
 * - `rex-img://localhost/avatar/{envId}[?v={rev}]`
 * - `rex-img://localhost/ext?url={encodedHttpsUrl}`
 */
export function resolveRexImageUrl(
  rawUrl: string | null | undefined,
): string | null {
  if (!rawUrl) return null;
  const trimmed = rawUrl.trim().replace(/[\t\n\r]/g, "");
  if (!trimmed) return null;

  if (trimmed.startsWith("rex-img://localhost/")) {
    const rest = trimmed.slice("rex-img://localhost/".length);
    return `http://rex-img.localhost/${rest}`;
  }

  if (/^https:/i.test(trimmed)) return resolveRexImageUrl(buildExtImgUrl(trimmed));
  if (/^http:\/\/rex-img\.localhost\//i.test(trimmed)) return trimmed;
  if (/^http:|^[\\/]{2}/i.test(trimmed)) return null;

  // Block dangerous schemes if an untrusted string ever reaches an <img>
  const lower = trimmed.toLowerCase();
  if (
    lower.startsWith("javascript:") ||
    lower.startsWith("vbscript:") ||
    lower.startsWith("file:") ||
    lower.startsWith("data:")
  ) {
    return null;
  }

  return trimmed;
}

/** Build a fallback Drivemby Primary/Backdrop/Logo URL directly if needed. */
export function buildRexImgUrl(
  catalogId: string,
  itemId: string,
  imageType: "Primary" | "Backdrop" | "Logo" = "Primary",
  index = 0,
  tag?: string | null,
): string {
  const base = `http://rex-img.localhost/${encodeURIComponent(catalogId)}/${encodeURIComponent(itemId)}/${imageType}/${index}`;
  return tag ? `${base}?tag=${encodeURIComponent(tag)}` : base;
}

/**
 * Build a controlled environment custom avatar URI (P4-B5):
 * `rex-img://localhost/avatar/{envId}?v={rev}`
 */
export function buildAvatarImgUrl(envId: string, rev = 1): string {
  const safeId = encodeURIComponent(envId.trim());
  const safeRev = Number.isFinite(rev) && rev >= 0 ? Math.floor(rev) : 1;
  return `rex-img://localhost/avatar/${safeId}?v=${safeRev}`;
}

/**
 * Build a controlled external image proxy URI for RexScript modules (P4-B5).
 * Strictly accepts `https://` URLs with no embedded userinfo; returns `null`
 * for `http://`, `javascript:`, `data:`, `file:`, `rex-img://`, or malformed URLs.
 */
export function buildExtImgUrl(
  httpsUrl: string | null | undefined,
): string | null {
  if (!httpsUrl) return null;
  const trimmed = httpsUrl.trim();
  if (!trimmed) return null;

  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return null;
  }

  if (parsed.protocol !== "https:") return null;
  if (parsed.username || parsed.password) return null;
  if (!parsed.hostname) return null;

  return `rex-img://localhost/ext?url=${encodeURIComponent(parsed.toString())}`;
}
