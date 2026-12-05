import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import {
  DownloadIcon,
  ExternalLinkIcon,
  TrashIcon,
} from "@/design-system/icons";
import {
  SettingsCard,
  type SettingsPaneProps,
} from "@/components/settings/SettingsPaneShell";
import {
  Button,
  IconButton,
  SpecBadge,
  TextField,
} from "@/components/ui/Primitives";
import { SegmentedControl } from "@/components/ui/SegmentedControl";
import { Switch } from "@/components/ui/Switch";
import { useAboutInfo, useFeedbackRecords } from "@/data/hooks";
import { qk } from "@/data/keys";
import { dictionaries } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { formatShortDate, formatShortTime } from "@/lib/format";
import { feedbackCreate, feedbackDelete } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useToastStore } from "@/stores/toastStore";
import type { FeedbackCategory } from "@/types/phase4";

/**
 * Pane 16: Feedback & Improvements (Spec §9.2).
 * Local feedback form (`feedbackCreate`), redacted diagnostics toggle & export,
 * and history list (`feedbackList` / `feedbackDelete`).
 */
export function FeedbackPane(_props: SettingsPaneProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const fb = t.settingsPanes.feedback;
  const pushToast = useToastStore((s) => s.push);
  const qc = useQueryClient();

  const { data: records = [] } = useFeedbackRecords();
  const { data: about } = useAboutInfo();

  const [category, setCategory] = useState<FeedbackCategory>("bug");
  const [title, setTitle] = useState("");
  const [content, setContent] = useState("");
  const [contact, setContact] = useState("");
  const [includeDiagnostics, setIncludeDiagnostics] = useState(true);
  const [submitting, setSubmitting] = useState(false);
  const [deletingId, setDeletingId] = useState<string | null>(null);

  const handleSubmit = async () => {
    if (!title.trim() || !content.trim()) return;
    setSubmitting(true);
    try {
      await feedbackCreate({
        category,
        title: title.trim(),
        content: content.trim(),
        contact: contact.trim() || undefined,
        includeDiagnostics,
      });
      setTitle("");
      setContent("");
      setContact("");
      await qc.invalidateQueries({ queryKey: qk.feedbacks() });
      pushToast({ message: fb.savedToast, tone: "success" });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setSubmitting(false);
    }
  };

  const handleDelete = async (id: string) => {
    setDeletingId(id);
    try {
      await feedbackDelete(id);
      await qc.invalidateQueries({ queryKey: qk.feedbacks() });
      pushToast({ message: t.common.delete, tone: "info" });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setDeletingId(null);
    }
  };

  const handleExportDiagnostics = () => {
    const payload = {
      exportedAt: new Date().toISOString(),
      appVersion: about?.appVersion ?? "unknown",
      tauriVersion: about?.tauriVersion ?? "unknown",
      webview2Version: about?.webview2Version ?? null,
      libmpvApiVersion: about?.libmpvApiVersion ?? null,
      rexScriptVersion: about?.rexScriptVersion ?? "0.0.6",
      platform: about?.platform ?? "windows",
      arch: about?.arch ?? "x86_64",
      locale,
      note: "All secrets, tokens, passwords, and API keys are excluded.",
    };
    const blob = new Blob([JSON.stringify(payload, null, 2)], {
      type: "application/json",
    });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `rex-diagnostics-${new Date().toISOString().slice(0, 10)}.json`;
    a.click();
    URL.revokeObjectURL(url);
    pushToast({ message: fb.exportDiagnostics, tone: "info" });
  };

  return (
    <div data-testid="settings-pane-feedback" className="space-y-6">
      <SettingsCard title={fb.formCard} padded>
        <div className="space-y-1.5">
          <div className="text-[14px] font-medium text-fg">
            {fb.categoryLabel}
          </div>
          <SegmentedControl<FeedbackCategory>
            size="sm"
            value={category}
            onChange={setCategory}
            options={[
              { value: "bug", label: fb.catBug },
              { value: "feature", label: fb.catFeature },
              { value: "playback", label: fb.catPlayback },
              { value: "ui", label: fb.catUi },
              { value: "other", label: fb.catOther },
            ]}
          />
        </div>

        <TextField
          label={fb.titleLabel}
          value={title}
          maxLength={120}
          onChange={(e) => setTitle(e.target.value)}
          placeholder={fb.titlePlaceholder}
        />

        <div className="space-y-1.5">
          <div className="flex items-center justify-between text-[14px] font-medium text-fg">
            <span>{fb.contentLabel}</span>
            <span className="text-[12px] font-normal text-fg-subtle tabular-nums">
              {content.length} / 8000
            </span>
          </div>
          <textarea
            rows={4}
            maxLength={8000}
            value={content}
            onChange={(e) => setContent(e.target.value)}
            placeholder={fb.contentPlaceholder}
            className="w-full rounded-control border border-line bg-surface p-3 text-[14px] text-fg placeholder:text-fg-subtle focus:border-accent focus:outline-none"
          />
        </div>

        <TextField
          label={fb.contactLabel}
          value={contact}
          onChange={(e) => setContact(e.target.value)}
          placeholder="email@example.com"
        />

        <Switch
          checked={includeDiagnostics}
          label={fb.includeDiagnostics}
          onChange={setIncludeDiagnostics}
        />

        <div className="flex flex-wrap items-center gap-2 pt-1">
          <Button
            variant="primary"
            size="sm"
            loading={submitting}
            disabled={!title.trim() || !content.trim()}
            onClick={() => void handleSubmit()}
          >
            {fb.submitLocal}
          </Button>
          <Button
            variant="secondary"
            size="sm"
            leftIcon={<DownloadIcon size={14} />}
            onClick={handleExportDiagnostics}
          >
            {fb.exportDiagnostics}
          </Button>
          <Button
            variant="ghost"
            size="sm"
            rightIcon={<ExternalLinkIcon size={13} />}
            onClick={() =>
              window.open("https://github.com/issues", "_blank")
            }
          >
            {fb.openFeedbackPage}
          </Button>
        </div>
      </SettingsCard>

      {/* Feedback History */}
      <SettingsCard title={fb.historyCard}>
        {records.length === 0 ? (
          <div className="px-4 py-6 text-center text-[14px] text-fg-muted">
            {fb.emptyHistory}
          </div>
        ) : (
          records.map((rec) => (
            <div
              key={rec.id}
              className="flex items-start justify-between gap-3 px-4 py-3.5"
            >
              <div className="min-w-0 space-y-1">
                <div className="flex flex-wrap items-center gap-2">
                  <SpecBadge accent>{rec.category}</SpecBadge>
                  <span className="truncate text-[14px] font-semibold text-fg">
                    {rec.title}
                  </span>
                  <SpecBadge>{rec.status}</SpecBadge>
                </div>
                <p className="line-clamp-2 text-[12px] text-fg-muted">
                  {rec.content}
                </p>
                <div className="text-[12px] text-fg-subtle tabular-nums">
                  {formatShortDate(
                    new Date(rec.createdAt).toISOString(),
                    locale,
                  )}{" "}
                  {formatShortTime(rec.createdAt, locale)}
                </div>
              </div>
              <IconButton
                size="sm"
                variant="ghost"
                disabled={deletingId === rec.id}
                label={t.common.delete}
                onClick={() => void handleDelete(rec.id)}
              >
                <TrashIcon size={14} className="text-danger" />
              </IconButton>
            </div>
          ))
        )}
      </SettingsCard>
    </div>
  );
}
