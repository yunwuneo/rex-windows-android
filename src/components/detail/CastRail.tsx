import { useMemo, useState } from "react";
import { UserIcon } from "@/design-system/icons";
import { Rail } from "@/components/media/Rail";
import { dictionaries } from "@/i18n";
import { resolveRexImageUrl } from "@/lib/rexImg";
import { useAppStore } from "@/stores/appStore";
import { useNavStore } from "@/stores/navStore";
import type { PersonDto } from "@/types/phase1";

export interface CastRailProps {
  people: PersonDto[];
  catalogId?: string;
  installId?: string;
  title?: string;
  maxItems?: number;
  getScrollTop?: () => number;
  onSelectPerson?: (person: PersonDto) => void;
}

function getRolePriority(kind?: string | null): number {
  const k = (kind ?? "").toLowerCase();
  if (k === "director" || k === "creator") return 0;
  if (k === "writer" || k === "producer") return 1;
  if (k === "actor" || k === "gueststar") return 2;
  return 3;
}

function PersonAvatarCircle({
  name,
  src,
}: {
  name: string;
  src?: string | null;
}) {
  const resolved = resolveRexImageUrl(src);
  const [failed, setFailed] = useState(false);

  if (resolved && !failed) {
    return (
      <div className="h-[88px] w-[88px] overflow-hidden rounded-full border border-line bg-group">
        <img
          src={resolved}
          alt={name}
          loading="lazy"
          decoding="async"
          onError={() => setFailed(true)}
          className="h-full w-full object-cover object-top"
        />
      </div>
    );
  }

  const initial = name.trim().slice(0, 1).toUpperCase();
  return (
    <div className="flex h-[88px] w-[88px] flex-col items-center justify-center rounded-full border border-line bg-group text-fg-muted">
      {initial ? (
        <span className="text-[20px] font-semibold leading-none text-fg-muted">
          {initial}
        </span>
      ) : (
        <UserIcon size={28} className="text-fg-subtle" />
      )}
    </div>
  );
}

/**
 * Horizontal Cast & Crew rail with 88px circular avatars (Phase 4 UI/UX Spec §6.1).
 * Prioritizes directors/creators, limits to 24 people, and pushes the `person` route on click.
 */
export function CastRail({
  people,
  catalogId,
  installId,
  title,
  maxItems = 24,
  getScrollTop,
  onSelectPerson,
}: CastRailProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const push = useNavStore((s) => s.push);

  const ordered = useMemo(() => {
    const valid = people.filter((p) => Boolean(p.name?.trim()));
    return [...valid]
      .sort((a, b) => getRolePriority(a.kind) - getRolePriority(b.kind))
      .slice(0, maxItems);
  }, [people, maxItems]);

  if (ordered.length === 0) return null;

  const handleOpen = (person: PersonDto) => {
    if (onSelectPerson) {
      onSelectPerson(person);
      return;
    }
    const personId = person.id?.trim() || `name:${person.name.trim()}`;
    push(
      {
        name: "person",
        personId,
        personName: person.name,
        catalogId,
        installId,
        roleHint: person.role || person.kind || undefined,
        avatarUrl: person.primaryUrl ?? undefined,
      },
      {
        scrollTop: getScrollTop?.() ?? 0,
        focusKey: `person:${personId}`,
      },
    );
  };

  return (
    <div data-testid="cast-rail" className="mt-8">
      <Rail title={title ?? t.detailExtra.castCrew} arrowTopOffset={58}>
        {ordered.map((person, idx) => {
          const key = person.id
            ? `${person.id}-${idx}`
            : `${person.name}-${person.role ?? idx}`;
          const roleText = person.role?.trim() || person.kind?.trim() || "";
          return (
            <button
              key={key}
              type="button"
              data-focus-key={`person:${person.id ?? person.name}`}
              onClick={() => handleOpen(person)}
              className="group flex w-[104px] shrink-0 cursor-pointer flex-col items-center rounded-card p-1 text-center transition-colors hover:bg-group/60 focus-visible:outline-2 focus-visible:outline-accent"
            >
              <div className="transition-colors group-hover:ring-2 group-hover:ring-accent/40 rounded-full">
                <PersonAvatarCircle
                  name={person.name}
                  src={person.primaryUrl}
                />
              </div>
              <div className="mt-2.5 w-full truncate text-[14px] font-semibold leading-[20px] text-fg group-hover:text-accent">
                {person.name}
              </div>
              {roleText && (
                <div className="mt-0.5 w-full truncate text-[12px] leading-[16px] text-fg-muted">
                  {roleText}
                </div>
              )}
            </button>
          );
        })}
      </Rail>
    </div>
  );
}
