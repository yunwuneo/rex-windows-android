import { useState } from "react";
import { EyeIcon, EyeOffIcon } from "@/design-system/icons";
import { Select } from "@/components/ui/Select";
import { IconButton, TextField } from "@/components/ui/Primitives";
import type { ParamItemDto } from "@/types/rexscript";

/** Evaluate `belongTo` conditional visibility against current param values. */
export function isParamVisible(
  param: ParamItemDto,
  values: Record<string, string>,
  allParams: ParamItemDto[],
): boolean {
  if (!param.belongTo) return true;
  const parentName = param.belongTo.paramName;
  const parentDef = allParams.find((p) => p.name === parentName);
  const currentParentVal = values[parentName] ?? parentDef?.value ?? "";
  return param.belongTo.value.includes(currentParentVal);
}

/** Build initial param values map from `ParamItemDto[]` defaults + existing overrides. */
export function buildInitialParamValues(
  params: ParamItemDto[] | undefined,
  existing?: Record<string, string>,
): Record<string, string> {
  const out: Record<string, string> = {};
  for (const p of params ?? []) {
    if (existing && existing[p.name] !== undefined) {
      out[p.name] = existing[p.name];
    } else if (p.value !== undefined) {
      out[p.name] = p.value;
    } else if (p.type === "enumeration" && p.enumOptions?.[0]) {
      out[p.name] = p.enumOptions[0].value;
    } else {
      out[p.name] = "";
    }
  }
  return out;
}

const SKIP_AUTO_TYPES = new Set([
  "page",
  "offset",
  "constant",
  "userId",
  "configId",
  "timezone",
]);

/**
 * Reusable dynamic form renderer for RexScript `ParamItemDto[]` supporting
 * `enumeration`, `input`, `count`, `language`, `sensitive` masking, and `belongTo` linkage.
 */
export function ParamForm({
  params,
  values,
  onChange,
  compact = false,
}: {
  params: ParamItemDto[];
  values: Record<string, string>;
  onChange: (next: Record<string, string>) => void;
  compact?: boolean;
}) {
  const [revealed, setRevealed] = useState<Record<string, boolean>>({});

  const visibleParams = params.filter(
    (p) => !SKIP_AUTO_TYPES.has(p.type) && isParamVisible(p, values, params),
  );

  if (visibleParams.length === 0) return null;

  const setField = (name: string, val: string) => {
    onChange({ ...values, [name]: val });
  };

  return (
    <div className={compact ? "space-y-2.5" : "space-y-3.5"}>
      {visibleParams.map((p) => {
        const val = values[p.name] ?? p.value ?? "";
        if (
          p.type === "enumeration" &&
          p.enumOptions &&
          p.enumOptions.length > 0
        ) {
          return (
            <div key={p.name} className="space-y-1">
              <div className="flex items-center justify-between gap-2">
                <label className="text-[12px] font-medium text-fg">
                  {p.title || p.name}
                </label>
                {p.description && (
                  <span className="truncate text-[12px] text-fg-subtle">
                    {p.description}
                  </span>
                )}
              </div>
              <Select
                size={compact ? "sm" : "md"}
                value={val}
                onChange={(v) => setField(p.name, v)}
                options={p.enumOptions.map((o) => ({
                  value: o.value,
                  label: o.title || o.value,
                }))}
                className="w-full"
              />
            </div>
          );
        }

        const isSecret = Boolean(p.sensitive);
        const showSecret = Boolean(revealed[p.name]);
        const placeholder =
          p.placeholders?.[0]?.title ??
          p.placeholders?.[0]?.value ??
          p.description ??
          "";

        return (
          <div key={p.name} className="space-y-1">
            <TextField
              label={p.title || p.name}
              type={
                isSecret && !showSecret
                  ? "password"
                  : p.type === "count"
                    ? "number"
                    : "text"
              }
              value={val}
              placeholder={placeholder}
              helperText={p.description}
              onChange={(e) => setField(p.name, e.target.value)}
              rightAdornment={
                isSecret ? (
                  <IconButton
                    label={showSecret ? "Hide" : "Show"}
                    size="sm"
                    onClick={() =>
                      setRevealed((r) => ({ ...r, [p.name]: !r[p.name] }))
                    }
                  >
                    {showSecret ? (
                      <EyeOffIcon size={14} />
                    ) : (
                      <EyeIcon size={14} />
                    )}
                  </IconButton>
                ) : undefined
              }
            />
            {p.placeholders && p.placeholders.length > 0 && (
              <div className="flex flex-wrap gap-1 pt-0.5">
                {p.placeholders.slice(0, 6).map((ph) => (
                  <button
                    key={ph.value}
                    type="button"
                    onClick={() => setField(p.name, ph.value)}
                    className="cursor-pointer rounded-full border border-line bg-group/60 px-2 py-0.5 text-[12px] font-medium text-fg-muted transition-colors hover:border-line-strong hover:text-fg"
                  >
                    {ph.title || ph.value}
                  </button>
                ))}
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
}
