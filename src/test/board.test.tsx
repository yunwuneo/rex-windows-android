import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { adaptDrivembyItem, adaptPersonDto } from "@/components/board/adapters";
import { BoardSection } from "@/components/board/BoardSection";
import { BOARD_STYLE_REGISTRY } from "@/components/board/styles";
import { BoardHorizontalRail } from "@/components/board/styles/types";
import { dictionaries } from "@/i18n";
import { HomePage } from "@/pages/main/HomePage";
import { useEnvironmentStore } from "@/stores/environmentStore";
import { ALL_BOARD_WIDGET_STYLES, type BoardWidgetStyle, type HomeBoardDto } from "@/types/phase4";
import { board, catalog, environment, itemList, movie, section } from "./fixtures";
import { renderWithQueries, resetStores } from "./render";
import { enableTauri, invokeMock, stubCommand } from "./tauriMock";

const t = dictionaries.en;
const geometry: Record<BoardWidgetStyle, string[]> = {
  banner: ["@min-[660px]/main:aspect-[2.8/1]"],
  stack: ["aspect-[2/3]", "grid-cols-2"],
  stackEditorial: ["@min-[660px]/main:aspect-[2/1]", "grid-rows-2"],
  posterCollage: ["grid-cols-3", "aspect-[2/3]"],
  cover: ["w-[168px]", "aspect-[2/3]"],
  list: ["grid-cols-2", "h-[74px]"],
  listCompact: ["h-[56px]"],
  posterWall: ["grid-flow-col", "grid-rows-2", "aspect-[2/3]"],
  backdropFeature: ["@min-[660px]/main:w-[min(66cqw,560px)]", "aspect-video"],
  fullWidthBackdrop: ["aspect-video"],
  fullWidthPoster: ["@min-[660px]/main:w-[148px]", "aspect-[2/3]"],
  fullWidthWatchProgress: ["@min-[660px]/main:w-[240px]"],
  personRail: ["@min-[660px]/main:w-[88px]", "rounded-full"],
};

beforeEach(resetStores);

describe("board rendering", () => {
  it("fades only the scrollable edges of a horizontal rail", () => {
    renderWithQueries(<BoardHorizontalRail ariaLabel="Featured">
      <div className="snap-start">Featured film</div>
    </BoardHorizontalRail>);
    const rail = screen.getByRole("region", { name: "Featured" });
    Object.defineProperties(rail, {
      clientWidth: { value: 320 },
      scrollWidth: { value: 640 },
    });
    const scrollLeft = () => screen.queryByRole("button", { name: "Scroll left" });
    const scrollRight = () => screen.queryByRole("button", { name: "Scroll right" });

    fireEvent.scroll(rail, { target: { scrollLeft: 0 } });
    expect(scrollLeft()).toBeNull();
    expect(scrollRight()).toBeInTheDocument();
    expect(rail.style.maskImage).toContain("black 0%");

    fireEvent.scroll(rail, { target: { scrollLeft: 160 } });
    expect(scrollLeft()).toBeInTheDocument();
    expect(rail.style.maskImage).toContain("transparent, black 24px");

    fireEvent.scroll(rail, { target: { scrollLeft: 0.5 } });
    expect(scrollLeft()).toBeNull();
    expect(rail.style.maskImage).toContain("black 0%");
  });

  it.each(ALL_BOARD_WIDGET_STYLES)("%s renders its fixture and responsive geometry", (style) => {
    const Style = BOARD_STYLE_REGISTRY[style];
    const item = style === "personRail"
      ? adaptPersonDto({ id: "p", name: "Ada Actor", role: "Pilot" })
      : adaptDrivembyItem(movie(undefined, {
          overview: "A film description", productionYear: 2024, childCount: 4,
          images: { primaryUrl: "rex-img://localhost/library/film/Primary/0" },
        }), "en", { rank: 1, subPosters: ["rex-img://localhost/library/sub/Primary/0"] });
    renderWithQueries(<Style items={[item]} section={{ ...section, style }} locale="en" onOpenItem={vi.fn()} />);
    const container = screen.getByTestId(`board-style-${style}`);
    expect(within(container).getAllByText(item.title).length).toBeGreaterThan(0);
    const classes = Array.from(container.querySelectorAll("[class]")).flatMap((node) => [...node.classList]);
    expect(classes).toEqual(expect.arrayContaining(geometry[style]));
    if (style === "posterWall") expect(container.querySelector("[style*='142px']")).toBeInTheDocument();
  });

  it("isolates an error, retries just that section and keeps the empty state local", async () => {
    enableTauri();
    stubCommand("drivemby_catalog_list", () => [catalog]);
    stubCommand("rexscript_list_modules", () => []);
    const latest = vi.fn().mockRejectedValueOnce({ code: "network.offline", message: "Offline" })
      .mockResolvedValueOnce([movie("Recovered film")]);
    stubCommand("drivemby_get_latest", latest);
    stubCommand("drivemby_get_items", ({ params }) =>
      (params as { parentId?: string }).parentId === "empty" ? itemList() : itemList(movie()));
    const callbacks = { onOpenItem: vi.fn(), onOpenSectionAll: vi.fn() };
    renderWithQueries(<>
      <BoardSection section={{ ...section, sectionId: "retry", source: { kind: "drivemby_latest" } }} {...callbacks} />
      <BoardSection section={section} {...callbacks} />
      <BoardSection section={{ ...section, sectionId: "empty", source: { kind: "drivemby_items", parentId: "empty" } }} {...callbacks} />
    </>);
    expect(await screen.findByTestId("board-section-error")).toBeInTheDocument();
    expect(await screen.findByText("Midnight Screening")).toBeInTheDocument();
    expect(await within(screen.getByTestId("board-section-empty")).findByText(t.board.editor.emptySection)).toBeInTheDocument();
    await userEvent.click(within(screen.getByTestId("board-section-retry")).getByRole("button", { name: t.common.retry }));
    expect(await screen.findByText("Recovered film")).toBeInTheDocument();
    expect(latest).toHaveBeenCalledTimes(2);
    expect(invokeMock.mock.calls.filter(([command]) => command === "drivemby_get_items")).toHaveLength(2);
  });

  it("renders a missing imported module as a placeholder without executing it", async () => {
    enableTauri();
    stubCommand("drivemby_catalog_list", () => []);
    stubCommand("rexscript_list_modules", () => []);
    renderWithQueries(<BoardSection
      section={{ ...section, source: { kind: "rexscript_module", widgetId: "catalog.module", moduleId: "trending", params: {} } }}
      onOpenItem={vi.fn()} onOpenSectionAll={vi.fn()}
    />);
    expect(await screen.findByTestId("board-section-missing-module")).toHaveTextContent("catalog.module");
    expect(invokeMock.mock.calls.some(([name]) => name === "rexscript_list")).toBe(false);
  });
});

describe("home board editor", () => {
  function renderHome(activeBoard: HomeBoardDto) {
    enableTauri();
    stubCommand("environment_list", () => [environment]);
    stubCommand("board_list", () => [activeBoard]);
    stubCommand("drivemby_catalog_list", () => [catalog]);
    stubCommand("drivemby_get_items", () => itemList(movie()));
    stubCommand("rexscript_list_modules", () => []);
    stubCommand("smb_share_list", () => []);
    return renderWithQueries(<HomePage
      onConnectDrivemby={vi.fn()} onManageDrivemby={vi.fn()} onAddSmb={vi.fn()} getScrollTop={() => 0}
    />);
  }

  it("isolates draft edits, supports undo/redo and discards without any write", async () => {
    renderHome(board);
    await userEvent.click(await screen.findByTestId("home-edit-btn"));
    const input = within(screen.getByTestId("board-section-featured")).getByRole("textbox");
    fireEvent.change(input, { target: { value: "Draft heading" } });
    const store = () => useEnvironmentStore.getState();
    expect(store().boardsByEnv[environment.id][0].sections[0].title).toBe(section.title);
    await userEvent.click(screen.getByTestId("home-editor-undo"));
    expect(input).toHaveValue(section.title);
    await userEvent.click(screen.getByTestId("home-editor-redo"));
    expect(input).toHaveValue("Draft heading");
    await userEvent.click(screen.getByTestId("home-editor-cancel"));
    await userEvent.click(screen.getByTestId("home-editor-discard-confirm"));
    await waitFor(() => expect(screen.queryByTestId("home-editor-bar")).not.toBeInTheDocument());
    expect(screen.getByRole("button", { name: section.title })).toBeInTheDocument();
    expect(invokeMock.mock.calls.some(([name]) => name === "board_update")).toBe(false);
  });

  it("blocks editing a locked board", async () => {
    renderHome({ ...board, locked: true });
    expect(await screen.findByTestId("home-locked-badge")).toBeInTheDocument();
    expect(screen.queryByTestId("home-edit-btn")).not.toBeInTheDocument();
    expect(screen.queryByTestId("home-editor-bar")).not.toBeInTheDocument();
    expect(useEnvironmentStore.getState().boardEditor.active).toBe(false);
  });

  it("requires confirmation to detach a subscribed board", async () => {
    renderHome({ ...board, sourceType: "subscribed", sourceUrl: "https://example.com/board.json" });
    await userEvent.click(await screen.findByTestId("home-detach-sub-btn"));
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
    expect(screen.queryByTestId("home-editor-bar")).not.toBeInTheDocument();
    expect(invokeMock.mock.calls.some(([name]) => name === "board_detach_subscription")).toBe(false);
  });
});
