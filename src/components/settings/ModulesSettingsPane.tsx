import {
  FileCode2,
  FolderGit2,
  KeyRound,
  Link2,
  Play,
  RefreshCw,
  RotateCcw,
  Settings2,
  ShieldAlert,
  Trash2,
  Upload,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { InlineBanner } from "@/components/ui/Primitives";
import type { Locale } from "@/i18n";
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
  rexscriptRollbackModule,
  rexscriptSetModuleEnabled,
  rexscriptSetModuleParams,
  rexscriptSetTmdbConfig,
  rexscriptTestInvoke,
  rexscriptUninstallModule,
  rexscriptUpdateModule,
} from "@/lib/tauri";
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

export function ModulesSettingsPane({ locale }: ModulesSettingsPaneProps) {
  const pushToast = useToastStore((s) => s.push);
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

  // Module params editor state (captures initial `rev` on open for optimistic CAS, Medium 4)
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

  // Cache state
  const [includeSharedCache, setIncludeSharedCache] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);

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

  const handleUninstallModule = async (mod: InstalledModuleDto) => {
    setBusyId(mod.installId);
    try {
      await rexscriptUninstallModule(mod.installId);
      if (editingParamsFor === mod.installId) {
        setEditingParamsFor(null);
        setEditingParamsRev(null);
      }
      if (testingFor === mod.installId) setTestingFor(null);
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
    <div className="space-y-6">
      {/* 1. TMDB Bridge Config Card */}
      <section className="rex-card space-y-4 p-5">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2.5">
            <KeyRound size={17} className="text-accent" />
            <h2 className="text-[15px] font-semibold">
              {zh ? "TMDB 桥配置（Widget.tmdb.get）" : "TMDB Bridge (Widget.tmdb.get)"}
            </h2>
          </div>
          <span
            className={`rounded-full px-2.5 py-0.5 text-[11px] font-medium ${
              tmdb.apiKeyIsSet
                ? "bg-accent-soft text-accent"
                : "bg-group text-fg-subtle"
            }`}
          >
            {tmdb.apiKeyIsSet
              ? zh
                ? "已配置 API Key"
                : "API Key Configured"
              : zh
                ? "未配置"
                : "Not Configured"}
          </span>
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
              className="h-9 w-full rounded-control border border-line bg-group px-3 text-[13px] text-fg outline-none focus:border-accent"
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
              className="h-9 w-full rounded-control border border-line bg-group px-3 text-[13px] text-fg outline-none focus:border-accent"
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
          <button
            type="button"
            disabled={savingTmdb}
            onClick={() => void handleSaveTmdb(false)}
            className="h-8 cursor-pointer rounded-control bg-accent px-3.5 text-[12px] font-semibold text-white disabled:opacity-50"
          >
            {zh ? "保存 TMDB 配置" : "Save TMDB Config"}
          </button>
          {tmdb.apiKeyIsSet && (
            <button
              type="button"
              disabled={savingTmdb}
              onClick={() => void handleSaveTmdb(true)}
              className="h-8 cursor-pointer rounded-control border border-line bg-group px-3 text-[12px] font-medium text-fg-muted hover:text-fg disabled:opacity-50"
            >
              {zh ? "清除 Key" : "Clear Key"}
            </button>
          )}
        </div>
      </section>

      {/* 2. Import Module / Source Card */}
      <section className="rex-card space-y-4 p-5">
        <div className="flex items-center justify-between">
          <h2 className="text-[15px] font-semibold">
            {zh ? "导入 RexScript 模块（v0.0.6）" : "Import RexScript Module (v0.0.6)"}
          </h2>
          <div className="flex gap-1 rounded-control bg-group p-0.5">
            {(
              [
                ["url", zh ? "单脚本链接" : "Script URL", Link2],
                ["source", zh ? "模块源 JSON" : "Source JSON", FolderGit2],
                ["local", zh ? "本地 .js" : "Local .js", FileCode2],
              ] as const
            ).map(([tab, label, Icon]) => (
              <button
                key={tab}
                type="button"
                onClick={() => setImportTab(tab)}
                className={`flex h-7 cursor-pointer items-center gap-1.5 rounded-[7px] px-2.5 text-[12px] font-medium transition-colors ${
                  importTab === tab
                    ? "bg-surface text-accent shadow-xs"
                    : "text-fg-muted hover:text-fg"
                }`}
              >
                <Icon size={13} />
                {label}
              </button>
            ))}
          </div>
        </div>

        {importTab === "local" ? (
          <div className="flex items-center justify-between rounded-control border border-dashed border-line-strong bg-group/40 p-4">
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
            <button
              type="button"
              disabled={importing}
              onClick={() => fileInputRef.current?.click()}
              className="ml-4 flex h-8 shrink-0 cursor-pointer items-center gap-1.5 rounded-control bg-accent px-3.5 text-[12px] font-semibold text-white disabled:opacity-50"
            >
              <Upload size={13} />
              {zh ? "选择 .js 文件" : "Choose .js File"}
            </button>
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
              className="h-9 flex-1 rounded-control border border-line bg-group px-3 text-[13px] text-fg outline-none focus:border-accent"
            />
            <button
              type="button"
              disabled={importing || !importUrlInput.trim()}
              onClick={() => void handleRemoteImport()}
              className="h-9 cursor-pointer rounded-control bg-accent px-4 text-[12px] font-semibold text-white disabled:opacity-50"
            >
              {importing
                ? zh
                  ? "导入中…"
                  : "Importing…"
                : zh
                  ? "导入"
                  : "Import"}
            </button>
          </div>
        )}
      </section>

      {/* 3. Installed Modules List */}
      <section className="space-y-3">
        <div className="flex items-center justify-between">
          <h2 className="text-[14px] font-semibold text-fg">
            {zh ? `已安装模块 (${modules.length})` : `Installed Modules (${modules.length})`}
          </h2>
          <span className="text-[11px] text-fg-subtle">
            {zh
              ? "外部脚本拥有对其自身全局参数的访问权，请仅安装可信来源"
              : "Scripts receive their own configured parameters; install trusted modules only"}
          </span>
        </div>

        {modules.length === 0 ? (
          <div className="rex-card p-6 text-center text-[13px] text-fg-muted">
            {zh
              ? "尚未安装任何 RexScript 模块。可通过上方链接、模块源 JSON 或本地 .js 文件导入。"
              : "No RexScript modules installed yet. Import one above via URL, source manifest JSON, or local .js file."}
          </div>
        ) : (
          <div className="space-y-3">
            {modules.map((mod) => {
              const isBusy = busyId === mod.installId;
              const isEditingParams = editingParamsFor === mod.installId;
              const isTesting = testingFor === mod.installId;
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
                <div key={mod.installId} className="rex-card space-y-3 p-4">
                  <div className="flex items-start justify-between gap-3">
                    <div className="min-w-0 space-y-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-[14px] font-semibold text-fg">
                          {mod.title}
                        </span>
                        <span className="rounded bg-group px-1.5 py-0.5 font-mono text-[11px] text-fg-muted tabular-nums">
                          v{mod.version}
                        </span>
                        <span className="text-[11px] text-fg-subtle">
                          {mod.widgetId} · req {mod.requiredVersion}
                        </span>
                        {mod.isDisabled && (
                          <span className="rounded-full bg-group px-2 py-0.5 text-[10px] font-medium text-fg-subtle">
                            {zh ? "已停用" : "Disabled"}
                          </span>
                        )}
                      </div>
                      {mod.description && (
                        <p className="text-[12px] text-fg-muted">
                          {mod.description}
                        </p>
                      )}
                      <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
                        {mod.capabilities.map((cap) => (
                          <span
                            key={cap}
                            className="rounded-full bg-accent-soft px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-accent"
                          >
                            {cap}
                          </span>
                        ))}
                        {mod.author && (
                          <span className="text-[11px] text-fg-subtle">
                            · {mod.author}
                          </span>
                        )}
                        <span className="text-[11px] text-fg-subtle">
                          · {mod.metadata.modules.length}{" "}
                          {zh ? "个入口" : "entries"}
                        </span>
                      </div>
                    </div>

                    <div className="flex shrink-0 items-center gap-1.5">
                      <label className="mr-1 flex cursor-pointer items-center gap-1.5 text-[12px] text-fg-muted">
                        <input
                          type="checkbox"
                          disabled={isBusy}
                          checked={!mod.isDisabled}
                          onChange={() => void handleToggleEnabled(mod)}
                          className="h-4 w-4 accent-[var(--accent)]"
                        />
                        {zh ? "启用" : "Enabled"}
                      </label>

                      {(mod.metadata.globalParams?.length ?? 0) > 0 && (
                        <button
                          type="button"
                          onClick={() => void openParamsEditor(mod)}
                          title={zh ? "配置全局参数" : "Configure Parameters"}
                          className={`flex h-7 w-7 cursor-pointer items-center justify-center rounded-control border border-line ${
                            isEditingParams
                              ? "border-accent bg-accent-soft text-accent"
                              : "bg-group text-fg-muted hover:text-fg"
                          }`}
                        >
                          <Settings2 size={14} />
                        </button>
                      )}

                      <button
                        type="button"
                        onClick={() => openTestRunner(mod)}
                        title={zh ? "测试运行" : "Test Invoke"}
                        className={`flex h-7 w-7 cursor-pointer items-center justify-center rounded-control border border-line ${
                          isTesting
                            ? "border-accent bg-accent-soft text-accent"
                            : "bg-group text-fg-muted hover:text-fg"
                        }`}
                      >
                        <Play size={13} />
                      </button>

                      {mod.sourceUrl && (
                        <button
                          type="button"
                          disabled={isBusy}
                          onClick={() => void handleUpdateModule(mod)}
                          title={zh ? "检查更新" : "Update Module"}
                          className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-control border border-line bg-group text-fg-muted hover:text-fg disabled:opacity-40"
                        >
                          <RefreshCw size={13} />
                        </button>
                      )}

                      {mod.hasPreviousVersion && (
                        <button
                          type="button"
                          disabled={isBusy}
                          onClick={() => void handleRollbackModule(mod)}
                          title={zh ? "回滚至上一版本" : "Rollback to Previous Version"}
                          className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-control border border-line bg-group text-fg-muted hover:text-fg disabled:opacity-40"
                        >
                          <RotateCcw size={13} />
                        </button>
                      )}

                      <button
                        type="button"
                        disabled={isBusy}
                        onClick={() => void handleUninstallModule(mod)}
                        title={zh ? "卸载模块" : "Uninstall Module"}
                        className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-control border border-line bg-group text-fg-muted hover:text-red-400 disabled:opacity-40"
                      >
                        <Trash2 size={13} />
                      </button>
                    </div>
                  </div>

                  {/* Inline Global Parameters Editor */}
                  {isEditingParams && (() => {
                    const declMap = new Map(
                      (mod.metadata.globalParams ?? []).map((d) => [d.name, d]),
                    );
                    const resolveEffectiveValue = (paramName: string): string => {
                      const d = paramDrafts[paramName];
                      if (d?.action === "set") return d.value;
                      if (d?.action === "clear") return "";
                      const existing = paramsList.find((item) => item.name === paramName);
                      return existing?.value ?? existing?.defaultValue ?? declMap.get(paramName)?.value ?? "";
                    };
                    return (
                    <div className="space-y-3 rounded-control border border-line bg-group/50 p-3.5">
                      <div className="flex items-center justify-between text-[12px] font-semibold text-fg">
                        <div className="flex items-center gap-2">
                          <ShieldAlert size={14} className="text-accent" />
                          {zh ? "模块全局参数配置" : "Module Global Parameters"}
                        </div>
                        {editingParamsRev !== null && (
                          <span className="font-mono text-[10px] font-normal text-fg-subtle tabular-nums">
                            rev #{editingParamsRev}
                          </span>
                        )}
                      </div>
                      {paramsList.map((p) => {
                        const decl = declMap.get(p.name);
                        if (decl?.belongTo) {
                          const parentVal = resolveEffectiveValue(decl.belongTo.paramName);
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
                        const isEnum = paramType === "enumeration" && enumOptions.length > 0;
                        const isNumeric =
                          paramType === "count" ||
                          paramType === "page" ||
                          paramType === "offset";
                        const datalistId =
                          decl?.placeholders && decl.placeholders.length > 0
                            ? `param-ph-${mod.installId}-${p.name}`
                            : undefined;

                        return (
                          <div key={p.name} className="space-y-1">
                            <div className="flex items-center justify-between text-[12px]">
                              <span className="font-medium text-fg">
                                {p.title}{" "}
                                <code className="text-[11px] text-fg-subtle">
                                  ({p.name})
                                </code>
                              </span>
                              <div className="flex items-center gap-2">
                                <span className="rounded bg-surface px-1.5 py-0.5 font-mono text-[10px] text-fg-subtle">
                                  {paramType}
                                </span>
                                {p.isSensitive && (
                                  <span className="text-[11px] text-accent">
                                    {p.isSet
                                      ? zh
                                        ? "已加密保存"
                                        : "Saved securely"
                                      : zh
                                        ? "敏感凭据"
                                        : "Sensitive"}
                                  </span>
                                )}
                              </div>
                            </div>
                            {isConstant ? (
                              <div className="flex h-8 items-center rounded-control border border-line bg-surface/60 px-2.5 font-mono text-[12px] text-fg-muted">
                                {p.value ?? p.defaultValue ?? decl?.value ?? "—"}
                              </div>
                            ) : isFolder ? (
                              <div className="flex h-8 items-center rounded-control border border-dashed border-line bg-surface/60 px-2.5 text-[11px] text-fg-subtle">
                                {zh
                                  ? "宿主受控目录引用（仅支持只读展示）"
                                  : "Host-managed folder reference (read-only)"}
                              </div>
                            ) : (
                              <div className="flex gap-2">
                                {isEnum ? (
                                  <select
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
                                    className="h-8 flex-1 rounded-control border border-line bg-surface px-2.5 text-[12px] text-fg outline-none focus:border-accent"
                                  >
                                    {!enumOptions.some((o) => o.value === draft.value) && (
                                      <option value="">
                                        {zh ? "请选择…" : "Select…"}
                                      </option>
                                    )}
                                    {enumOptions.map((opt) => (
                                      <option key={opt.value} value={opt.value}>
                                        {opt.title} ({opt.value})
                                      </option>
                                    ))}
                                  </select>
                                ) : (
                                  <>
                                    <input
                                      type={
                                        p.isSensitive
                                          ? "password"
                                          : isNumeric
                                            ? "number"
                                            : "text"
                                      }
                                      list={datalistId}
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
                                          : (p.defaultValue ?? p.description ?? "")
                                      }
                                      className="h-8 flex-1 rounded-control border border-line bg-surface px-2.5 text-[12px] text-fg outline-none focus:border-accent"
                                    />
                                    {datalistId && decl?.placeholders && (
                                      <datalist id={datalistId}>
                                        {decl.placeholders.map((ph) => (
                                          <option key={ph.value} value={ph.value}>
                                            {ph.title}
                                          </option>
                                        ))}
                                      </datalist>
                                    )}
                                  </>
                                )}
                                {p.isSet && (
                                  <button
                                    type="button"
                                    onClick={() =>
                                      setParamDrafts((prev) => ({
                                        ...prev,
                                        [p.name]: { action: "clear", value: "" },
                                      }))
                                    }
                                    className={`h-8 cursor-pointer rounded-control border px-2.5 text-[11px] ${
                                      draft.action === "clear"
                                        ? "border-red-500/60 bg-red-500/10 text-red-400"
                                        : "border-line bg-surface text-fg-muted"
                                    }`}
                                  >
                                    {zh ? "清除" : "Clear"}
                                  </button>
                                )}
                              </div>
                            )}
                            {p.description && (
                              <div className="text-[11px] text-fg-subtle">
                                {p.description}
                              </div>
                            )}
                          </div>
                        );
                      })}
                      <div className="flex justify-end gap-2 pt-1">
                        <button
                          type="button"
                          onClick={() => {
                            setEditingParamsFor(null);
                            setEditingParamsRev(null);
                          }}
                          className="h-7 cursor-pointer rounded-control border border-line bg-surface px-3 text-[12px] text-fg-muted"
                        >
                          {zh ? "取消" : "Cancel"}
                        </button>
                        <button
                          type="button"
                          disabled={savingParams}
                          onClick={() => void saveModuleParams(mod)}
                          className="h-7 cursor-pointer rounded-control bg-accent px-3 text-[12px] font-semibold text-white disabled:opacity-50"
                        >
                          {zh ? "保存参数" : "Save"}
                        </button>
                      </div>
                    </div>
                    );
                  })()}

                  {/* Inline Test Runner Inspector */}
                  {isTesting && (
                    <div className="space-y-2.5 rounded-control border border-line bg-group/50 p-3.5">
                      <div className="flex flex-wrap items-center gap-2">
                        <select
                          value={testFnName}
                          onChange={(e) => setTestFnName(e.target.value)}
                          className="h-8 flex-1 rounded-control border border-line bg-surface px-2.5 text-[12px] text-fg"
                        >
                          {allFns.map((f, idx) => (
                            <option key={`${f.fn}-${idx}`} value={f.fn}>
                              {f.label}
                            </option>
                          ))}
                        </select>
                        <button
                          type="button"
                          disabled={testRunning || !testFnName}
                          onClick={() => void runTestEntry(mod)}
                          className="h-8 cursor-pointer rounded-control bg-accent px-3.5 text-[12px] font-semibold text-white disabled:opacity-50"
                        >
                          {testRunning
                            ? zh
                              ? "执行中…"
                              : "Running…"
                            : zh
                              ? "执行入口"
                              : "Run Entry"}
                        </button>
                      </div>
                      <input
                        type="text"
                        value={testParamsJson}
                        onChange={(e) => setTestParamsJson(e.target.value)}
                        placeholder='{"page":"1"}'
                        className="h-8 w-full rounded-control border border-line bg-surface px-2.5 font-mono text-[12px] text-fg outline-none focus:border-accent"
                      />
                      {testError && (
                        <InlineBanner tone="danger">{testError}</InlineBanner>
                      )}
                      {testResult && (
                        <div className="space-y-1.5">
                          <div className="text-[11px] text-fg-subtle tabular-nums">
                            {zh
                              ? `耗时 ${testResult.durationMs} ms · 日志 ${testResult.logs.length} 条`
                              : `Completed in ${testResult.durationMs} ms · ${testResult.logs.length} log(s)`}
                          </div>
                          <pre className="rex-scroll max-h-52 overflow-auto rounded-control border border-line bg-surface p-2.5 font-mono text-[11px] text-fg">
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
          <h2 className="text-[14px] font-semibold text-fg">
            {zh ? `模块来源 (${sources.length})` : `Module Sources (${sources.length})`}
          </h2>
          <div className="rex-card divide-y divide-line">
            {sources.map((src) => (
              <div
                key={src.id}
                className="flex items-center justify-between gap-3 px-4 py-3"
              >
                <div className="min-w-0">
                  <div className="truncate text-[13px] font-medium text-fg">
                    {src.title || src.normalizedUri}
                  </div>
                  <div className="truncate text-[11px] text-fg-subtle">
                    [{src.kind}] {src.normalizedUri}
                  </div>
                  {src.lastError && (
                    <div className="truncate text-[11px] text-red-400">
                      {src.lastError}
                    </div>
                  )}
                </div>
                <div className="flex shrink-0 items-center gap-1.5">
                  {(src.kind === "single_url" || src.kind === "source_json") && (
                    <button
                      type="button"
                      disabled={busyId === src.id}
                      onClick={() => void handleRefreshSource(src)}
                      className="flex h-7 cursor-pointer items-center gap-1 rounded-control border border-line bg-group px-2.5 text-[11px] text-fg-muted hover:text-fg disabled:opacity-40"
                    >
                      <RefreshCw size={12} />
                      {zh ? "刷新" : "Refresh"}
                    </button>
                  )}
                  <button
                    type="button"
                    disabled={busyId === src.id}
                    onClick={() => void handleRemoveSource(src)}
                    className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-control border border-line bg-group text-fg-muted hover:text-red-400 disabled:opacity-40"
                  >
                    <Trash2 size={12} />
                  </button>
                </div>
              </div>
            ))}
          </div>
        </section>
      )}

      {/* 5. Module Cache Maintenance */}
      <section className="rex-card flex flex-wrap items-center justify-between gap-3 p-4">
        <div className="space-y-1">
          <div className="text-[13px] font-semibold text-fg">
            {zh ? "模块缓存清理" : "Module Cache Maintenance"}
          </div>
          <label className="flex cursor-pointer items-center gap-2 text-[12px] text-fg-muted">
            <input
              type="checkbox"
              checked={includeSharedCache}
              onChange={(e) => setIncludeSharedCache(e.target.checked)}
              className="h-3.5 w-3.5 accent-[var(--accent)]"
            />
            {zh
              ? "同时清理跨脚本共享缓存（Widget.sharedCache，不影响各模块独立存储）"
              : "Also clear shared cache (Widget.sharedCache; per-module storage is preserved)"}
          </label>
        </div>
        <button
          type="button"
          disabled={busyId === "clear-caches"}
          onClick={() => void handleClearCaches()}
          className="h-8 cursor-pointer rounded-control border border-line bg-group px-3.5 text-[12px] font-medium text-fg hover:border-accent hover:text-accent disabled:opacity-50"
        >
          {zh ? "清理模块缓存" : "Clear Caches"}
        </button>
      </section>
    </div>
  );
}
