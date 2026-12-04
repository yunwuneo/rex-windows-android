import { isTauriRuntime } from "@/lib/tauri";

/**
 * Convert Rust's token-free `rex-img://localhost/{catalogId}/{itemId}/{type}/{index}[?tag=...]`
 * into the Windows WebView2 custom-scheme HTTP URL `http://rex-img.localhost/...`.
 *
 * Backend `parse_rex_img_uri` in `src-tauri/src/drivemby/media_client.rs` accepts both
 * `rex-img://localhost/...` and `http://rex-img.localhost/...`.
 */
export function resolveRexImageUrl(
  rawUrl: string | null | undefined,
): string | null {
  if (!rawUrl) return null;
  const trimmed = rawUrl.trim();
  if (!trimmed) return null;

  if (trimmed.startsWith("rex-img://localhost/")) {
    const rest = trimmed.slice("rex-img://localhost/".length);
    if (isTauriRuntime()) {
      return `http://rex-img.localhost/${rest}`;
    }
    return `http://rex-img.localhost/${rest}`;
  }

  return trimmed;
}

/** Build a fallback Primary URL directly if needed (e.g. for history items). */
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
