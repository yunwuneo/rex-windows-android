import {
  CloudIcon,
  ExternalLinkIcon,
  FolderNetworkIcon,
  RefreshIcon,
} from "@/design-system/icons";
import { CloudNasIllustration } from "@/design-system/illustrations";
import { Button } from "@/components/ui/Primitives";
import { dictionaries } from "@/i18n";
import { useAppStore } from "@/stores/appStore";

export function OnboardingCard({
  compact = false,
  variant = "notConnected",
  hasSmbOnly = false,
  onConnectDrivemby,
  onAddSmb,
  onRefresh,
}: {
  compact?: boolean;
  variant?: "notConnected" | "libraryEmpty";
  hasSmbOnly?: boolean;
  onConnectDrivemby?: () => void;
  onAddSmb?: () => void;
  onRefresh?: () => void;
}) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];

  const isLibraryEmpty = variant === "libraryEmpty";

  return (
    <section
      className={`relative overflow-hidden rounded-panel border border-line bg-surface ${
        compact ? "min-h-[220px] p-6" : "min-h-[300px] p-6 @min-[660px]/main:p-10"
      }`}
      style={{
        backgroundImage:
          "radial-gradient(ellipse 60% 80% at 15% 30%, var(--accent-soft), transparent 70%)",
      }}
    >
      <div className="flex flex-col items-start gap-6 @min-[660px]/main:flex-row @min-[660px]/main:items-center @min-[660px]/main:gap-9">
        <div className="shrink-0">
          <CloudNasIllustration
            width={compact ? 132 : 200}
            height={compact ? 106 : 160}
          />
        </div>

        <div className="min-w-0 flex-1 space-y-3">
          <h2
            className={`font-bold tracking-tight text-fg ${
              compact ? "text-[20px] leading-[28px]" : "text-[28px] leading-[34px]"
            }`}
          >
            {isLibraryEmpty
              ? t.home.libraryEmpty.title
              : t.home.onboarding.title}
          </h2>
          <p className="max-w-[520px] text-[14px] leading-[22px] text-fg-muted">
            {isLibraryEmpty
              ? t.home.libraryEmpty.desc
              : t.home.onboarding.desc}
          </p>

          <div className="flex flex-wrap items-center gap-3 pt-1">
            {isLibraryEmpty ? (
              <>
                <Button
                  variant="primary"
                  rightIcon={<ExternalLinkIcon size={14} />}
                  onClick={() =>
                    window.open("https://drivemby.com/console", "_blank")
                  }
                >
                  {t.library.drivemby.openConsole}
                </Button>
                {onRefresh && (
                  <Button
                    variant="secondary"
                    leftIcon={<RefreshIcon size={15} />}
                    onClick={onRefresh}
                  >
                    {t.common.refresh}
                  </Button>
                )}
              </>
            ) : (
              <>
                {onConnectDrivemby && (
                  <Button variant="primary" onClick={onConnectDrivemby}>
                    {t.home.onboarding.cta}
                  </Button>
                )}
                {onAddSmb && (
                  <Button variant="secondary" onClick={onAddSmb}>
                    {t.home.onboarding.secondary}
                  </Button>
                )}
                <a
                  href="https://drivemby.com"
                  target="_blank"
                  rel="noreferrer"
                  className="inline-flex items-center gap-1 px-2 text-[13px] font-medium text-fg-muted hover:text-accent"
                >
                  <span>{t.home.onboarding.link}</span>
                  <ExternalLinkIcon size={12} />
                </a>
              </>
            )}
          </div>

          {hasSmbOnly && !isLibraryEmpty && (
            <p className="pt-1 text-[12px] text-fg-subtle">
              {t.home.onboarding.smbOnlyNote}
            </p>
          )}
          {!isLibraryEmpty && (
            <p className="pt-1 text-[12px] leading-[18px] text-fg-subtle">
              {t.home.onboarding.portNotice}
            </p>
          )}
        </div>
      </div>

      {!compact && !isLibraryEmpty && (
        <div className="mt-7 grid grid-cols-1 gap-4 border-t border-line pt-6 @min-[660px]/main:grid-cols-3">
          <div className="flex items-start gap-3">
            <CloudIcon size={20} className="mt-0.5 shrink-0 text-accent" />
            <div>
              <div className="text-[14px] font-semibold text-fg">
                {t.home.onboarding.feature1}
              </div>
              <div className="text-[12px] text-fg-muted">
                {t.home.onboarding.feature1Desc}
              </div>
            </div>
          </div>
          <div className="flex items-start gap-3">
            <FolderNetworkIcon size={20} className="mt-0.5 shrink-0 text-accent" />
            <div>
              <div className="text-[14px] font-semibold text-fg">
                {t.home.onboarding.feature2}
              </div>
              <div className="text-[12px] text-fg-muted">
                {t.home.onboarding.feature2Desc}
              </div>
            </div>
          </div>
          <div className="flex items-start gap-3">
            <RefreshIcon size={20} className="mt-0.5 shrink-0 text-accent" />
            <div>
              <div className="text-[14px] font-semibold text-fg">
                {t.home.onboarding.feature3}
              </div>
              <div className="text-[12px] text-fg-muted">
                {t.home.onboarding.feature3Desc}
              </div>
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
