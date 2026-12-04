import { EmptyClockIllustration } from "@/design-system/illustrations";
import { EmptyState } from "@/components/ui/Primitives";
import { dictionaries } from "@/i18n";
import { useAppStore } from "@/stores/appStore";

export function CalendarPage() {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];

  return (
    <div className="rex-page-pad py-12">
      <EmptyState
        illustration={<EmptyClockIllustration />}
        title={t.nav.calendar}
        description={t.watch.calendar.placeholder}
      />
    </div>
  );
}
