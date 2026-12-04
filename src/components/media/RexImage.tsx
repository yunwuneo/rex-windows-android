import { useState, type ImgHTMLAttributes } from "react";
import { FilmIcon } from "@/design-system/icons";
import { resolveRexImageUrl } from "@/lib/rexImg";

export interface RexImageProps
  extends Omit<ImgHTMLAttributes<HTMLImageElement>, "src"> {
  src: string | null | undefined;
  fallbackTitle?: string;
  fallbackMode?: "poster" | "backdrop" | "logo";
}

export function RexImage({
  src,
  fallbackTitle = "",
  fallbackMode = "poster",
  className = "",
  alt = "",
  ...rest
}: RexImageProps) {
  const resolved = resolveRexImageUrl(src);
  const [loadedUrl, setLoadedUrl] = useState<string | null>(null);
  const [failedUrl, setFailedUrl] = useState<string | null>(null);

  const isFailed = !resolved || failedUrl === resolved;
  const isLoaded = Boolean(resolved && loadedUrl === resolved);

  if (isFailed) {
    if (fallbackMode === "logo") return null;
    return (
      <div
        className={`flex h-full w-full flex-col items-center justify-center gap-2 bg-group px-3 text-center text-fg-subtle ${className}`}
      >
        <FilmIcon size={fallbackMode === "backdrop" ? 36 : 28} className="opacity-60" />
        {fallbackTitle && (
          <span className="line-clamp-3 text-[12px] font-medium leading-[16px] text-fg-muted">
            {fallbackTitle}
          </span>
        )}
      </div>
    );
  }

  return (
    <div className="relative h-full w-full overflow-hidden bg-group">
      {!isLoaded && fallbackMode === "poster" && fallbackTitle && (
        <div className="absolute inset-0 flex items-center justify-center text-[28px] font-bold text-fg-subtle opacity-60">
          {fallbackTitle.trim().slice(0, 1).toUpperCase()}
        </div>
      )}
      <img
        src={resolved}
        alt={alt}
        loading="lazy"
        decoding="async"
        onLoad={() => setLoadedUrl(resolved)}
        onError={() => setFailedUrl(resolved)}
        className={`h-full w-full transition-opacity duration-[180ms] ${
          isLoaded ? "opacity-100" : "opacity-0"
        } ${className}`}
        {...rest}
      />
    </div>
  );
}
