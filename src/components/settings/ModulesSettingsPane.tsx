import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangleIcon,
  FileJsonIcon,
  FileTextIcon,
  KeyIcon,
  LinkIcon,
  PlayIcon,
  RefreshIcon,
  RotateCcwIcon,
  ShieldIcon,
  SlidersIcon,
  TrashIcon,
  UploadIcon,
} from "@/design-system/icons";
import { Dialog } from "@/components/ui/Dialog";
import { DragHandle, useListDrag } from "@/components/ui/DragHandle";
import {
  Button,
  IconButton,
  InlineBanner,
  SpecBadge,
} from "@/components/ui/Primitives";
import { SegmentedControl } from "@/components/ui/SegmentedControl";
import { Select } from "@/components/ui/Select";
import { Switch } from "@/components/ui/Switch";
import { dictionaries, type Locale } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import {
  isTauriRuntime,
  listenRexScriptModulesChanged,
  listenRexScriptTmdbChanged,
  rexscriptClearCaches,
  rexscriptGetModuleParams,
  rexscriptGetTmdbConfig,
  rexscriptImportLocal,
  rexscriptImportSource,
  rexscriptImportUrl,
  rexscriptListModules,
  rexscriptListSources,
  rexscriptRefreshSource,
  rexscriptRemoveSource,
  rexscriptReorderModules,
  rexscriptRollbackModule,
  rexscriptSetModuleEnabled,
  rexscriptSetModuleParams,
  rexscriptSetTmdbConfig,
  rexscriptTestInvoke,
  rexscriptUninstallModule,
  rexscriptUpdateModule,
} from "@/lib/tauri";
import { useEnvironmentStore } from "@/stores/environmentStore";
import { useToastStore } from "@/stores/toastStore";
import type {
  InstalledModuleDto,
  ModuleParamValueDto,
  ModuleParamWriteItem,
  ScriptSourceDto,
  TestInvokeResultDto,
  TmdbConfigDto,
} from "@/types/rexscript";

type ImportTab = "url" | "source" | "local";

const MAX_LOCAL_SCRIPT_BYTES = 4 * 1024 * 1024;

interface ModulesSettingsPaneProps {
  locale: Locale;
}

/**
 * Pane 10: RexScript Modules Management (Upgraded for Phase 4 Spec §9.2).
 * Zero lucide-react icons, semantic tokens only, DragHandle reorder (`rexscriptReorderModules`),
 * duplicate widgetId conflict warning, home board reference counts & uninstall impact confirmation.
 */
export function ModulesSettingsPane({ locale }: ModulesSettingsPaneProps) {
  const pushToast = useToastStore((s) => s.push);
  const boardsByEnv = useEnvironmentStore((s) => s.boardsByEnv);
  const environments = useEnvironmentStore((s) => s.environments);
  const t = dictionaries[locale];
  const zh = locale === "zh-Hans";

  const [modules, setModules] = useState<InstalledModuleDto[]>([]);
  const [sources, setSources] = useState<ScriptSourceDto[]>([]);
  const [tmdb, setTmdb] = useState<TmdbConfigDto>({
    apiKeyIsSet: false,
    storageDegraded: false,
    rev: 0,
  });

  // TMDB form state
  const [tmdbKeyInput, setTmdbKeyInput] = useState("");
  const [tmdbProxyInput, setTmdbProxyInput] = useState("");
  const [savingTmdb, setSavingTmdb] = useState(false);

  // Import state
  const [importTab, setImportTab] = useState<ImportTab>("url");
  const [importUrlInput, setImportUrlInput] = useState("");
  const [importing, setImporting] = useState(false);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  // Module params editor state
  const [editingParamsFor, setEditingParamsFor] = useState<string | null>(null);
  const [editingParamsRev, setEditingParamsRev] = useState<number | null>(null);
  const [paramsList, setParamsList] = useState<ModuleParamValueDto[]>([]);
  const [paramDrafts, setParamDrafts] = useState<
    Record<string, { action: "keep" | "set" | "clear"; value: string }>
  >({});
  const [savingParams, setSavingParams] = useState(false);

  // Test runner state
  const [testingFor, setTestingFor] = useState<string | null>(null);
  const [testFnName, setTestFnName] = useState("");
  const [testParamsJson, setTestParamsJson] = useState("{}");
  const [testRunning, setTestRunning] = useState(false);
  const [testResult, setTestResult] = useState<TestInvokeResultDto | null>(null);
  const [testError, setTestError] = useState<string | null>(null);

  // Cache & Uninstall confirm state
  const [includeSharedCache, setIncludeSharedCache] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [uninstallTarget, setUninstallTarget] =
    useState<InstalledModuleDto | null>(null);

  // Compute duplicate widgetIds and home board references per module
  const duplicateWidgetIds = useMemo(() => {
    const counts = new Map<string, number>();
    for (const m of modules) {
      counts.set(m.widgetId, (counts.get(m.widgetId) ?? 0) + 1);
    }
    const dups = new Set<string>();
    for (const [id, c] of counts) {
      if (c > 1) dups.add(id);
    }
    return dups;
  }, [modules]);

  const boardRefsByModule = useMemo(() => {
    const map = new Map<string, Map<string, string>>();
    const allBoards = environments.flatMap((env) => boardsByEnv[env.id] ?? []);
    for (const board of allBoards) {
      for (const sec of board.sections) {
        const source = sec.source;
        if (source.kind !== "rexscript" && source.kind !== "rexscript_module") continue;
        const keys = [source.kind === "rexscript" ? source.installId : undefined, source.widgetId].filter(
          (k): k is string => Boolean(k),
        );
        for (const k of keys) {
          const references = map.get(k) ?? new Map<string, string>();
          references.set(board.id, board.name);
          map.set(k, references);
        }
      }
    }
    return map;
  }, [boardsByEnv, environments]);

  const getAffectedBoards = (mod: InstalledModuleDto) => {
    const byInstall = boardRefsByModule.get(mod.installId) ?? [];
    const byWidget = boardRefsByModule.get(mod.widgetId) ?? [];
    return [...new Map([...byInstall, ...byWidget])];
  };

  const reloadAll = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const [mods, srcs, tmdbCfg] = await Promise.all([
        rexscriptListModules(),
        rexscriptListSources(),
        rexscriptGetTmdbConfig(),
      ]);
      setModules(mods);
      setSources(srcs);
      setTmdb(tmdbCfg);
      setTmdbProxyInput(tmdbCfg.proxyBaseUrl ?? "");
    } catch (err) {
      const parsed = parseAppError(err);
      pushToast({
        message: getLocalizedErrorMessage(parsed, locale),
        tone: "danger",
      });
    }
  }, [locale, pushToast]);

  useEffect(() => {
    void reloadAll();
    let unlistenMods: (() => void) | undefined;
    let unlistenTmdb: (() => void) | undefined;
    void listenRexScriptModulesChanged(() => {
      void reloadAll();
    }).then((fn) => {
      unlistenMods = fn;
    });
    void listenRexScriptTmdbChanged(() => {
      void reloadAll();
    }).then((fn) => {
      unlistenTmdb = fn;
    });
    return () => {
      unlistenMods?.();
      unlistenTmdb?.();
    };
  }, [reloadAll]);

  const showError = (err: unknown) => {
    const parsed = parseAppError(err);
    pushToast({
      message: parsed.message || getLocalizedErrorMessage(parsed, locale),
      tone: "danger",
    });
  };

  // --- Reorder Handler ---
  const handleMoveModule = async (idx: number, delta: number) => {
    const target = idx + delta;
    if (delta === 0 || target < 0 || target >= modules.length) return;
    const next = [...modules];
    const [moved] = next.splice(idx, 1);
    next.splice(target, 0, moved);
    setModules(next);
    try {
      await rexscriptReorderModules(next.map((m) => m.installId));
    } catch (err) {
      showError(err);
      void reloadAll();
    }
  };

  const moduleDrag = useListDrag(modules.map((module) => module.installId), handleMoveModule);

  // --- TMDB Handlers ---
  const handleSaveTmdb = async (clearKey = false) => {
    if (!isTauriRuntime()) return;
    setSavingTmdb(true);
    try {
      const action = clearKey
        ? "clear"
        : tmdbKeyInput.trim()
          ? "set"
          : "keep";
      const updated = await rexscriptSetTmdbConfig({
        apiKeyAction: action,
        apiKey: action === "set" ? tmdbKeyInput.trim() : undefined,
        proxyBaseUrl: tmdbProxyInput.trim() || null,
        expectedRev: tmdb.rev,
      });
      setTmdb(updated);
      setTmdbKeyInput("");
      setTmdbProxyInput(updated.proxyBaseUrl ?? "");
      pushToast({
        message: zh ? "TMDB 桥配置已保存" : "TMDB bridge configuration saved",
        tone: "success",
      });
    } catch (err) {
      showError(err);
      void reloadAll();
    } finally {
      setSavingTmdb(false);
    }
  };

  // --- Import Handlers ---
  const handleRemoteImport = async () => {
    const url = importUrlInput.trim();
    if (!url || !isTauriRuntime()) return;
    setImporting(true);
    try {
      if (importTab === "url") {
        const dto = await rexscriptImportUrl(url);
        setImportUrlInput("");
        pushToast({
          message: zh
            ? `已导入模块「${dto.title}」(${dto.version})`
            : `Imported module "${dto.title}" (${dto.version})`,
          tone: "success",
        });
      } else {
        const report = await rexscriptImportSource(url);
        setImportUrlInput("");
        const okCount = report.installed.length;
        const failCount = report.failures.length;
        pushToast({
          message: zh
            ? `模块源导入完成：成功 ${okCount} 个${failCount > 0 ? `，失败 ${failCount} 个` : ""}`
            : `Source imported: ${okCount} installed${failCount > 0 ? `, ${failCount} failed` : ""}`,
          tone: failCount > 0 ? "warning" : "success",
        });
      }
      await reloadAll();
    } catch (err) {
      showError(err);
    } finally {
      setImporting(false);
    }
  };

  const handleLocalFileChange = async (
    e: React.ChangeEvent<HTMLInputElement>,
  ) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file || !isTauriRuntime()) return;
    if (file.size > MAX_LOCAL_SCRIPT_BYTES) {
      pushToast({
        message: zh
          ? "本地脚本体积超过 4 MiB 上限，已拒绝读取"
          : "Local script exceeds the 4 MiB size limit",
        tone: "danger",
      });
      return;
    }
    setImporting(true);
    try {
      const content = await file.text();
      const dto = await rexscriptImportLocal(file.name, content);
      pushToast({
        message: zh
          ? `已从本地导入「${dto.title}」(${dto.version})`
          : `Imported local script "${dto.title}" (${dto.version})`,
        tone: "success",
      });
      await reloadAll();
    } catch (err) {
      showError(err);
    } finally {
      setImporting(false);
    }
  };

  // --- Module Actions ---
  const handleToggleEnabled = async (mod: InstalledModuleDto) => {
    setBusyId(mod.installId);
    try {
      await rexscriptSetModuleEnabled(mod.installId, mod.isDisabled, mod.rev);
      await reloadAll();
    } catch (err) {
      showError(err);
    } finally {
      setBusyId(null);
    }
  };

  const handleUpdateModule = async (mod: InstalledModuleDto) => {
    setBusyId(mod.installId);
    try {
      const updated = await rexscriptUpdateModule(mod.installId);
      pushToast({
        message: zh
          ? `已更新「${updated.title}」至 ${updated.version}`
          : `Updated "${updated.title}" to ${updated.version}`,
        tone: "success",
      });
      await reloadAll();
    } catch (err) {
      showError(err);
    } finally {
      setBusyId(null);
    }
  };

  const handleRollbackModule = async (mod: InstalledModuleDto) => {
    setBusyId(mod.installId);
    try {
      const rolled = await rexscriptRollbackModule(mod.installId);
      pushToast({
        message: zh
          ? `已回滚「${rolled.title}」至 ${rolled.version}`
          : `Rolled back "${rolled.title}" to ${rolled.version}`,
        tone: "success",
      });
      await reloadAll();
    } catch (err) {
      showError(err);
    } finally {
      setBusyId(null);
    }
  };

  const executeUninstallModule = async (mod: InstalledModuleDto) => {
    setBusyId(mod.installId);
    try {
      await rexscriptUninstallModule(mod.installId);
      if (editingParamsFor === mod.installId) {
        setEditingParamsFor(null);
        setEditingParamsRev(null);
      }
      if (testingFor === mod.installId) setTestingFor(null);
      setUninstallTarget(null);
      pushToast({
        message: zh
          ? `已卸载模块「${mod.title}」`
          : `Uninstalled module "${mod.title}"`,
        tone: "info",
      });
      await reloadAll();
    } catch (err) {
      showError(err);
    } finally {
      setBusyId(null);
    }
  };

  const requestUninstallModule = (mod: InstalledModuleDto) => {
    setUninstallTarget(mod);
  };

  // --- Module Parameters Editor ---
  const openParamsEditor = async (mod: InstalledModuleDto) => {
    if (editingParamsFor === mod.installId) {
      setEditingParamsFor(null);
      setEditingParamsRev(null);
      return;
    }
    try {
      const list = await rexscriptGetModuleParams(mod.installId);
      setParamsList(list);
      const drafts: Record<
        string,
        { action: "keep" | "set" | "clear"; value: string }
      > = {};
      for (const p of list) {
        drafts[p.name] = {
          action: "keep",
          value: p.isSensitive ? "" : (p.value ?? p.defaultValue ?? ""),
        };
      }
      setParamDrafts(drafts);
      setEditingParamsFor(mod.installId);
      setEditingParamsRev(mod.rev);
      setTestingFor(null);
    } catch (err) {
      showError(err);
    }
  };

  const saveModuleParams = async (mod: InstalledModuleDto) => {
    setSavingParams(true);
    try {
      const declMap = new Map(
        (mod.metadata.globalParams ?? []).map((d) => [d.name, d]),
      );
      const items: ModuleParamWriteItem[] = paramsList.map((p) => {
        const decl = declMap.get(p.name);
        if (decl?.type === "constant" || decl?.type === "folder") {
          return { name: p.name, action: "keep" };
        }
        const d = paramDrafts[p.name];
        if (!d) return { name: p.name, action: "keep" };
        if (d.action === "clear") return { name: p.name, action: "clear" };
        if (d.action === "set") {
          return { name: p.name, action: "set", value: d.value };
        }
        return { name: p.name, action: "keep" };
      });
      const expectedRev = editingParamsRev ?? mod.rev;
      const updated = await rexscriptSetModuleParams(
        mod.installId,
        items,
        expectedRev,
      );
      setParamsList(updated);
      setEditingParamsRev(expectedRev + 1);
      pushToast({
        message: zh ? "模块参数已保存" : "Module parameters saved",
        tone: "success",
      });
      await reloadAll();
    } catch (err) {
      showError(err);
    } finally {
      setSavingParams(false);
    }
  };

  // --- Test Runner ---
  const openTestRunner = (mod: InstalledModuleDto) => {
    if (testingFor === mod.installId) {
      setTestingFor(null);
      return;
    }
    const firstFn =
      mod.metadata.modules[0]?.functionName ??
      mod.metadata.search?.functionName ??
      "";
    setTestFnName(firstFn);
    setTestParamsJson("{}");
    setTestResult(null);
    setTestError(null);
    setTestingFor(mod.installId);
    setEditingParamsFor(null);
  };

  const runTestEntry = async (mod: InstalledModuleDto) => {
    if (!testFnName) return;
    let parsedParams: Record<string, string> = {};
    try {
      const raw = JSON.parse(testParamsJson || "{}") as Record<string, unknown>;
      for (const [k, v] of Object.entries(raw)) {
        if (v !== null && v !== undefined) {
          parsedParams[k] = String(v);
        }
      }
    } catch {
      setTestError(zh ? "参数 JSON 格式无效" : "Invalid params JSON");
      return;
    }
    setTestRunning(true);
    setTestError(null);
    setTestResult(null);
    try {
      const res = await rexscriptTestInvoke(
        mod.installId,
        testFnName,
        parsedParams,
      );
      setTestResult(res);
    } catch (err) {
      const parsed = parseAppError(err);
      setTestError(`[${parsed.code}] ${parsed.message}`);
    } finally {
      setTestRunning(false);
    }
  };

  const handleRefreshSource = async (src: ScriptSourceDto) => {
    setBusyId(src.id);
    try {
      const report = await rexscriptRefreshSource(src.id);
      pushToast({
        message: zh
          ? `已刷新来源：更新 ${report.installed.length} 个模块`
          : `Refreshed source: ${report.installed.length} module(s) synced`,
        tone: report.failures.length > 0 ? "warning" : "success",
      });
      await reloadAll();
    } catch (err) {
      showError(err);
    } finally {
      setBusyId(null);
    }
  };

  const handleRemoveSource = async (src: ScriptSourceDto) => {
    setBusyId(src.id);
    try {
      await rexscriptRemoveSource(src.id, false);
      await reloadAll();
    } catch (err) {
      showError(err);
    } finally {
      setBusyId(null);
    }
  };

  const handleClearCaches = async () => {
    setBusyId("clear-caches");
    try {
      await rexscriptClearCaches(includeSharedCache);
      pushToast({
        message: zh
          ? "模块缓存已清理（普通存储已保留）"
          : "Module caches cleared (module storage preserved)",
        tone: "success",
      });
    } catch (err) {
      showError(err);
    } finally {
      setBusyId(null);
    }
  };

  return (
    <div data-testid="settings-pane-modules" className="space-y-6">
      {/* 1. TMDB Bridge Config Card */}
      <section className="rex-card space-y-4 p-5">
        <div className="flex items-center justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <KeyIcon size={17} className="text-accent" />
            <h2 className="text-[16px] font-semibold">
              {zh
                ? "TMDB 桥配置（Widget.tmdb.get）"
                : "TMDB Bridge (Widget.tmdb.get)"}
            </h2>
          </div>
          <SpecBadge tone={tmdb.apiKeyIsSet ? "accent" : "default"}>
            {tmdb.apiKeyIsSet
              ? zh
                ? "已配置 API Key"
                : "API Key Configured"
              : zh
                ? "未配置"
                : "Not Configured"}
          </SpecBadge>
        </div>

        <div className="grid gap-3">
          <label className="space-y-1">
            <span className="text-[12px] font-medium text-fg-muted">
              {zh
                ? "TMDB API Key（v3 Key 或 v4 Bearer Token，仅存 Windows 凭据库）"
                : "TMDB API Key (v3 key or v4 Bearer token, stored in Windows Credential Manager)"}
            </span>
            <input
              type="password"
              value={tmdbKeyInput}
              onChange={(e) => setTmdbKeyInput(e.target.value)}
              placeholder={
                tmdb.apiKeyIsSet
                  ? zh
                    ? "已保存，输入新值可替换"
                    : "Saved — enter a new value to replace"
                  : zh
                    ? "输入 TMDB API Key"
                    : "Enter TMDB API Key"
              }
              className="h-9 w-full rounded-control border border-line bg-group px-3 text-[14px] text-fg outline-none focus:border-accent"
            />
          </label>

          <label className="space-y-1">
            <span className="text-[12px] font-medium text-fg-muted">
              {zh
                ? "可选 HTTPS 反向代理基址（留空直连 https://api.themoviedb.org/3）"
                : "Optional HTTPS Reverse Proxy Base URL (leave empty for https://api.themoviedb.org/3)"}
            </span>
            <input
              type="url"
              value={tmdbProxyInput}
              onChange={(e) => setTmdbProxyInput(e.target.value)}
              placeholder="https://tmdb-proxy.example.com/3"
              className="h-9 w-full rounded-control border border-line bg-group px-3 text-[14px] text-fg outline-none focus:border-accent"
            />
          </label>

          {tmdbProxyInput.trim() && (
            <InlineBanner tone="warning">
              {zh
                ? "注意：配置自定义反代后，TMDB 请求凭据将发往该受信 HTTPS 反代源站，请仅填写你信任的反代地址。"
                : "Notice: Your TMDB credentials will be sent to this configured HTTPS proxy origin. Only use a proxy you trust."}
            </InlineBanner>
          )}
          {tmdb.storageDegraded && (
            <InlineBanner tone="warning">
              {zh
                ? "Windows 凭据管理器当前不可用，密钥仅保存在本次运行内存中。"
                : "Windows Credential Manager is unavailable; secrets are kept in volatile memory for this session only."}
            </InlineBanner>
          )}
        </div>

        <div className="flex items-center gap-2">
          <Button
            variant="primary"
            size="sm"
            loading={savingTmdb}
            onClick={() => void handleSaveTmdb(false)}
          >
            {zh ? "保存 TMDB 配置" : "Save TMDB Config"}
          </Button>
          {tmdb.apiKeyIsSet && (
            <Button
              variant="secondary"
              size="sm"
              disabled={savingTmdb}
              onClick={() => void handleSaveTmdb(true)}
            >
              {zh ? "清除 Key" : "Clear Key"}
            </Button>
          )}
        </div>
      </section>

      {/* 2. Import Module / Source Card */}
      <section className="rex-card space-y-4 p-5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 className="text-[16px] font-semibold">
            {zh
              ? "导入 RexScript 模块（v0.0.6）"
              : "Import RexScript Module (v0.0.6)"}
          </h2>
          <SegmentedControl<ImportTab>
            size="sm"
            value={importTab}
            onChange={setImportTab}
            options={[
              {
                value: "url",
                label: zh ? "单脚本链接" : "Script URL",
                icon: <LinkIcon size={13} />,
              },
              {
                value: "source",
                label: zh ? "模块源 JSON" : "Source JSON",
                icon: <FileJsonIcon size={13} />,
              },
              {
                value: "local",
                label: zh ? "本地 .js" : "Local .js",
                icon: <FileTextIcon size={13} />,
              },
            ]}
          />
        </div>

        {importTab === "local" ? (
          <div className="flex items-center justify-between gap-4 rounded-control border border-dashed border-line-strong bg-group/40 p-4">
            <div className="text-[12px] text-fg-muted">
              {zh
                ? "选择本机 UTF-8 `.js` 插件脚本，系统将在隔离探测 VM 中校验 WidgetMetadata 与入口函数后原子安装。"
                : "Choose a local UTF-8 .js module; it will be validated in an isolated probe VM before atomic installation."}
            </div>
            <input
              ref={fileInputRef}
              type="file"
              accept=".js,text/javascript,application/javascript"
              onChange={(e) => void handleLocalFileChange(e)}
              className="hidden"
            />
            <Button
              variant="primary"
              size="sm"
              loading={importing}
              leftIcon={<UploadIcon size={13} />}
              onClick={() => fileInputRef.current?.click()}
            >
              {zh ? "选择 .js 文件" : "Choose .js File"}
            </Button>
          </div>
        ) : (
          <div className="flex gap-2">
            <input
              type="url"
              value={importUrlInput}
              onChange={(e) => setImportUrlInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void handleRemoteImport();
              }}
              placeholder={
                importTab === "url"
                  ? "https://example.com/widgets/my-module.js"
                  : "https://example.com/widgets/manifest.json"
              }
              className="h-9 flex-1 rounded-control border border-line bg-group px-3 text-[14px] text-fg outline-none focus:border-accent"
            />
            <Button
              variant="primary"
              size="sm"
              loading={importing}
              disabled={!importUrlInput.trim()}
              onClick={() => void handleRemoteImport()}
            >
              {zh ? "导入" : "Import"}
            </Button>
          </div>
        )}
      </section>

      {/* 3. Installed Modules List */}
      <section className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 className="text-[16px] font-semibold text-fg tabular-nums">
            {zh
              ? `已安装模块 (${modules.length})`
              : `Installed Modules (${modules.length})`}
          </h2>
          <span className="text-[12px] text-fg-subtle">
            {zh
              ? "外部脚本拥有对其自身全局参数的访问权，请仅安装可信来源"
              : "Scripts receive their own configured parameters; install trusted modules only"}
          </span>
        </div>

        {modules.length === 0 ? (
          <div className="rex-card p-6 text-center text-[14px] text-fg-muted">
            {zh
              ? "尚未安装任何 RexScript 模块。可通过上方链接、模块源 JSON 或本地 .js 文件导入。"
              : "No RexScript modules installed yet. Import one above via URL, source manifest JSON, or local .js file."}
          </div>
        ) : (
          <div className="space-y-3">
            {modules.map((mod, modIdx) => {
              const isBusy = busyId === mod.installId;
              const isEditingParams = editingParamsFor === mod.installId;
              const isTesting = testingFor === mod.installId;
              const isDuplicate = duplicateWidgetIds.has(mod.widgetId);
              const affectedBoards = getAffectedBoards(mod);

              const allFns = [
                ...mod.metadata.modules.map((m) => ({
                  label: `${m.title} (${m.functionName})`,
                  fn: m.functionName,
                })),
                ...(mod.metadata.search
                  ? [
                      {
                        label: `Search: ${mod.metadata.search.title} (${mod.metadata.search.functionName})`,
                        fn: mod.metadata.search.functionName,
                      },
                    ]
                  : []),
              ];

              return (
                <div key={mod.installId} {...moduleDrag.targetProps(mod.installId)} className="rex-card relative space-y-3 p-4">
                  {moduleDrag.indicator(mod.installId)}
                  <div className="flex items-start justify-between gap-3">
                    <div className="flex min-w-0 items-start gap-2.5">
                      <DragHandle
                        {...moduleDrag.handleProps(mod.installId)}
                        itemLabel={mod.title}
                        onKeyboardMove={(d) => void handleMoveModule(modIdx, d)}
                        announcements={t.sidebar.dragAnnouncements}
                      />
                      <div className="min-w-0 space-y-1">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="text-[14px] font-semibold text-fg">
                            {mod.title}
                          </span>
                          <SpecBadge>v{mod.version}</SpecBadge>
                          <span className="text-[12px] text-fg-subtle tabular-nums">
                            {mod.widgetId} · req {mod.requiredVersion}
                          </span>
                          {mod.isDisabled && (
                            <SpecBadge>
                              {zh ? "已停用" : "Disabled"}
                            </SpecBadge>
                          )}
                          {isDuplicate && (
                            <SpecBadge tone="warning">
                              <AlertTriangleIcon size={11} className="mr-1" />
                              {zh ? "重复 widgetId" : "Duplicate widgetId"}
                            </SpecBadge>
                          )}
                          {affectedBoards.length > 0 && (
                            <SpecBadge tone="accent">
                              {zh
                                ? `首页引用 ${affectedBoards.length}`
                                : `${affectedBoards.length} board ref(s)`}
                            </SpecBadge>
                          )}
                        </div>
                        {mod.description && (
                          <p className="text-[12px] text-fg-muted">
                            {mod.description}
                          </p>
                        )}
                        <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
                          {mod.capabilities.map((cap) => (
                            <SpecBadge key={cap} accent>
                              {cap}
                            </SpecBadge>
                          ))}
                          {mod.author && (
                            <span className="text-[12px] text-fg-subtle">
                              · {mod.author}
                            </span>
                          )}
                          <span className="text-[12px] text-fg-subtle tabular-nums">
                            · {mod.metadata.modules.length}{" "}
                            {zh ? "个入口" : "entries"}
                          </span>
                        </div>
                      </div>
                    </div>

                    <div className="flex shrink-0 items-center gap-1.5">
                      <Switch
                        checked={!mod.isDisabled}
                        loading={isBusy}
                        ariaLabel={zh ? "启用模块" : "Enable module"}
                        onChange={() => void handleToggleEnabled(mod)}
                      />

                      {(mod.metadata.globalParams?.length ?? 0) > 0 && (
                        <IconButton
                          size="sm"
                          variant="surface"
                          active={isEditingParams}
                          label={zh ? "配置全局参数" : "Configure Parameters"}
                          onClick={() => void openParamsEditor(mod)}
                        >
                          <SlidersIcon size={14} />
                        </IconButton>
                      )}

                      <IconButton
                        size="sm"
                        variant="surface"
                        active={isTesting}
                        label={zh ? "测试运行" : "Test Invoke"}
                        onClick={() => openTestRunner(mod)}
                      >
                        <PlayIcon size={13} />
                      </IconButton>

                      {mod.sourceUrl && (
                        <IconButton
                          size="sm"
                          variant="surface"
                          disabled={isBusy}
                          label={zh ? "检查更新" : "Update Module"}
                          onClick={() => void handleUpdateModule(mod)}
                        >
                          <RefreshIcon size={13} />
                        </IconButton>
                      )}

                      {mod.hasPreviousVersion && (
                        <IconButton
                          size="sm"
                          variant="surface"
                          disabled={isBusy}
                          label={zh ? "回滚至上一版本" : "Rollback"}
                          onClick={() => void handleRollbackModule(mod)}
                        >
                          <RotateCcwIcon size={13} />
                        </IconButton>
                      )}

                      <IconButton
                        size="sm"
                        variant="surface"
                        disabled={isBusy}
                        label={zh ? "卸载模块" : "Uninstall Module"}
                        onClick={() => requestUninstallModule(mod)}
                      >
                        <TrashIcon size={13} className="text-danger" />
                      </IconButton>
                    </div>
                  </div>

                  {/* Inline Global Parameters Editor */}
                  {isEditingParams &&
                    (() => {
                      const declMap = new Map(
                        (mod.metadata.globalParams ?? []).map((d) => [
                          d.name,
                          d,
                        ]),
                      );
                      const resolveEffectiveValue = (
                        paramName: string,
                      ): string => {
                        const d = paramDrafts[paramName];
                        if (d?.action === "set") return d.value;
                        if (d?.action === "clear") return "";
                        const existing = paramsList.find(
                          (item) => item.name === paramName,
                        );
                        return (
                          existing?.value ??
                          existing?.defaultValue ??
                          declMap.get(paramName)?.value ??
                          ""
                        );
                      };
                      return (
                        <div className="space-y-3 rounded-control border border-line bg-group/50 p-3.5">
                          <div className="flex items-center justify-between text-[12px] font-semibold text-fg">
                            <div className="flex items-center gap-2">
                              <ShieldIcon size={14} className="text-accent" />
                              {zh
                                ? "模块全局参数配置"
                                : "Module Global Parameters"}
                            </div>
                            {editingParamsRev !== null && (
                              <span className="font-mono-code text-[12px] font-normal text-fg-subtle tabular-nums">
                                rev #{editingParamsRev}
                              </span>
                            )}
                          </div>
                          {paramsList.map((p) => {
                            const decl = declMap.get(p.name);
                            if (decl?.belongTo) {
                              const parentVal = resolveEffectiveValue(
                                decl.belongTo.paramName,
                              );
                              if (!decl.belongTo.value.includes(parentVal)) {
                                return null;
                              }
                            }
                            const draft = paramDrafts[p.name] ?? {
                              action: "keep" as const,
                              value: "",
                            };
                            const paramType = decl?.type ?? p.type;
                            const enumOptions = decl?.enumOptions ?? [];
                            const isConstant = paramType === "constant";
                            const isFolder = paramType === "folder";
                            const isEnum =
                              paramType === "enumeration" &&
                              enumOptions.length > 0;
                            const isNumeric =
                              paramType === "count" ||
                              paramType === "page" ||
                              paramType === "offset";

                            return (
                              <div key={p.name} className="space-y-1">
                                <div className="flex items-center justify-between text-[12px]">
                                  <span className="font-medium text-fg">
                                    {p.title}{" "}
                                    <code className="font-mono-code text-[12px] text-fg-subtle">
                                      ({p.name})
                                    </code>
                                  </span>
                                  <div className="flex items-center gap-2">
                                    <SpecBadge>{paramType}</SpecBadge>
                                    {p.isSensitive && (
                                      <SpecBadge accent>
                                        {p.isSet
                                          ? zh
                                            ? "已加密保存"
                                            : "Saved securely"
                                          : zh
                                            ? "敏感凭据"
                                            : "Sensitive"}
                                      </SpecBadge>
                                    )}
                                  </div>
                                </div>
                                {isConstant ? (
                                  <div className="font-mono-code flex h-8 items-center rounded-control border border-line bg-surface/60 px-2.5 text-[12px] text-fg-muted">
                                    {p.value ??
                                      p.defaultValue ??
                                      decl?.value ??
                                      "—"}
                                  </div>
                                ) : isFolder ? (
                                  <div className="flex h-8 items-center rounded-control border border-dashed border-line bg-surface/60 px-2.5 text-[12px] text-fg-subtle">
                                    {zh
                                      ? "宿主受控目录引用（仅支持只读展示）"
                                      : "Host-managed folder reference (read-only)"}
                                  </div>
                                ) : (
                                  <div className="flex gap-2">
                                    {isEnum ? (
                                      <Select
                                        size="sm"
                                        className="flex-1"
                                        value={draft.value}
                                        placeholder={
                                          zh ? "请选择…" : "Select…"
                                        }
                                        options={enumOptions.map((opt) => ({
                                          value: opt.value,
                                          label: `${opt.title} (${opt.value})`,
                                        }))}
                                        onChange={(val) =>
                                          setParamDrafts((prev) => ({
                                            ...prev,
                                            [p.name]: {
                                              action: "set",
                                              value: val,
                                            },
                                          }))
                                        }
                                      />
                                    ) : (
                                      <input
                                        type={
                                          p.isSensitive
                                            ? "password"
                                            : isNumeric
                                              ? "number"
                                              : "text"
                                        }
                                        value={draft.value}
                                        onChange={(e) =>
                                          setParamDrafts((prev) => ({
                                            ...prev,
                                            [p.name]: {
                                              action: "set",
                                              value: e.target.value,
                                            },
                                          }))
                                        }
                                        placeholder={
                                          p.isSensitive && p.isSet
                                            ? zh
                                              ? "已保存，输入新值替换"
                                              : "Saved — enter new value to replace"
                                            : (p.defaultValue ??
                                              p.description ??
                                              "")
                                        }
                                        className="h-8 flex-1 rounded-control border border-line bg-surface px-2.5 text-[12px] text-fg outline-none focus:border-accent"
                                      />
                                    )}
                                    {p.isSet && (
                                      <Button
                                        size="sm"
                                        variant={
                                          draft.action === "clear"
                                            ? "danger"
                                            : "secondary"
                                        }
                                        onClick={() =>
                                          setParamDrafts((prev) => ({
                                            ...prev,
                                            [p.name]: {
                                              action: "clear",
                                              value: "",
                                            },
                                          }))
                                        }
                                      >
                                        {zh ? "清除" : "Clear"}
                                      </Button>
                                    )}
                                  </div>
                                )}
                                {p.description && (
                                  <div className="text-[12px] text-fg-subtle">
                                    {p.description}
                                  </div>
                                )}
                              </div>
                            );
                          })}
                          <div className="flex justify-end gap-2 pt-1">
                            <Button
                              variant="ghost"
                              size="sm"
                              onClick={() => {
                                setEditingParamsFor(null);
                                setEditingParamsRev(null);
                              }}
                            >
                              {t.common.cancel}
                            </Button>
                            <Button
                              variant="primary"
                              size="sm"
                              loading={savingParams}
                              onClick={() => void saveModuleParams(mod)}
                            >
                              {zh ? "保存参数" : "Save"}
                            </Button>
                          </div>
                        </div>
                      );
                    })()}

                  {/* Inline Test Runner Inspector */}
                  {isTesting && (
                    <div className="space-y-2.5 rounded-control border border-line bg-group/50 p-3.5">
                      <div className="flex flex-wrap items-center gap-2">
                        <Select
                          size="sm"
                          className="flex-1"
                          value={testFnName}
                          options={allFns.map((f) => ({
                            value: f.fn,
                            label: f.label,
                          }))}
                          onChange={setTestFnName}
                        />
                        <Button
                          variant="primary"
                          size="sm"
                          loading={testRunning}
                          disabled={!testFnName}
                          onClick={() => void runTestEntry(mod)}
                        >
                          {zh ? "执行入口" : "Run Entry"}
                        </Button>
                      </div>
                      <input
                        type="text"
                        value={testParamsJson}
                        onChange={(e) => setTestParamsJson(e.target.value)}
                        placeholder='{"page":"1"}'
                        className="font-mono-code h-8 w-full rounded-control border border-line bg-surface px-2.5 text-[12px] text-fg outline-none focus:border-accent"
                      />
                      {testError && (
                        <InlineBanner tone="danger">{testError}</InlineBanner>
                      )}
                      {testResult && (
                        <div className="space-y-1.5">
                          <div className="text-[12px] text-fg-subtle tabular-nums">
                            {zh
                              ? `耗时 ${testResult.durationMs} ms · 日志 ${testResult.logs.length} 条`
                              : `Completed in ${testResult.durationMs} ms · ${testResult.logs.length} log(s)`}
                          </div>
                          <pre className="rex-scroll font-mono-code max-h-52 overflow-auto rounded-control border border-line bg-surface p-2.5 text-[12px] text-fg">
                            {JSON.stringify(testResult.payload, null, 2)}
                          </pre>
                        </div>
                      )}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </section>

      {/* 4. Script Sources */}
      {sources.length > 0 && (
        <section className="space-y-2.5">
          <h2 className="text-[16px] font-semibold text-fg tabular-nums">
            {zh
              ? `模块来源 (${sources.length})`
              : `Module Sources (${sources.length})`}
          </h2>
          <div className="rex-card divide-y divide-line">
            {sources.map((src) => (
              <div
                key={src.id}
                className="flex items-center justify-between gap-3 px-4 py-3"
              >
                <div className="min-w-0">
                  <div className="truncate text-[14px] font-medium text-fg">
                    {src.title || src.normalizedUri}
                  </div>
                  <div className="truncate text-[12px] text-fg-subtle">
                    [{src.kind}] {src.normalizedUri}
                  </div>
                  {src.lastError && (
                    <div className="truncate text-[12px] text-danger">
                      {src.lastError}
                    </div>
                  )}
                </div>
                <div className="flex shrink-0 items-center gap-1.5">
                  {(src.kind === "single_url" ||
                    src.kind === "source_json") && (
                    <Button
                      variant="secondary"
                      size="sm"
                      disabled={busyId === src.id}
                      leftIcon={<RefreshIcon size={12} />}
                      onClick={() => void handleRefreshSource(src)}
                    >
                      {t.common.refresh}
                    </Button>
                  )}
                  <IconButton
                    size="sm"
                    variant="surface"
                    disabled={busyId === src.id}
                    label={t.common.delete}
                    onClick={() => void handleRemoveSource(src)}
                  >
                    <TrashIcon size={13} className="text-danger" />
                  </IconButton>
                </div>
              </div>
            ))}
          </div>
        </section>
      )}

      {/* 5. Module Cache Maintenance */}
      <section className="rex-card flex flex-wrap items-center justify-between gap-3 p-4">
        <div className="min-w-0 flex-1 space-y-2">
          <div className="text-[14px] font-semibold text-fg">
            {zh ? "模块缓存清理" : "Module Cache Maintenance"}
          </div>
          <Switch
            checked={includeSharedCache}
            onChange={setIncludeSharedCache}
            label={
              zh
                ? "同时清理跨脚本共享缓存（Widget.sharedCache，不影响各模块独立存储）"
                : "Also clear shared cache (Widget.sharedCache; per-module storage is preserved)"
            }
          />
        </div>
        <Button
          variant="secondary"
          size="sm"
          loading={busyId === "clear-caches"}
          onClick={() => void handleClearCaches()}
        >
          {zh ? "清理模块缓存" : "Clear Caches"}
        </Button>
      </section>

      {/* Uninstall Confirmation Dialog when referenced by Home Boards */}
      <Dialog
        open={Boolean(uninstallTarget)}
        onClose={() => setUninstallTarget(null)}
        busy={busyId !== null}
        width={440}
        title={
          zh
            ? `确认卸载「${uninstallTarget?.title ?? ""}」？`
            : `Uninstall "${uninstallTarget?.title ?? ""}"?`
        }
        footer={
          <>
            <div />
            <div className="flex items-center gap-2">
              <Button
                variant="ghost"
                size="sm"
                onClick={() => setUninstallTarget(null)}
              >
                {t.common.cancel}
              </Button>
              <Button
                variant="danger"
                size="sm"
                loading={busyId !== null}
                onClick={() => {
                  if (uninstallTarget)
                    void executeUninstallModule(uninstallTarget);
                }}
              >
                {zh ? "确认卸载" : "Uninstall"}
              </Button>
            </div>
          </>
        }
      >
        <div className="space-y-3 text-[14px] leading-[22px] text-fg-muted">
          <p>
            {uninstallTarget && getAffectedBoards(uninstallTarget).length > 0
              ? (zh ? "以下首页配置正在引用此模块，卸载后对应区块将显示缺失提示：" : "The following home boards reference this module. Their sections will display a missing-module notice after uninstall:")
              : (zh ? "\u786e\u8ba4\u5378\u8f7d\u6b64\u6a21\u5757\uff1f" : "Uninstall this module?")}
          </p>
          <div className="flex flex-wrap gap-1.5">
            {uninstallTarget &&
              getAffectedBoards(uninstallTarget).map(([id, name]) => (
                <SpecBadge key={id} tone="warning">
                  {name}
                </SpecBadge>
              ))}
          </div>
        </div>
      </Dialog>
    </div>
  );
}
