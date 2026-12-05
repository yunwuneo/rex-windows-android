import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { dictionaries } from "@/i18n";
import { useAppStore } from "@/stores/appStore";
import { useEnvironmentStore } from "@/stores/environmentStore";
import { useToastStore } from "@/stores/toastStore";
import { SearchPage } from "@/pages/main/SearchPage";
import { useSearchStore } from "@/stores/searchStore";
import { board, catalog, environment, itemList, movie } from "./fixtures";
import { renderWithQueries, resetStores } from "./render";
import { enableTauri, invokeMock, stubCommand } from "./tauriMock";

const t = dictionaries.en;

function renderSearch() {
  return renderWithQueries(<SearchPage getScrollTop={() => 0} />);
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => { resolve = done; });
  return { promise, resolve };
}

beforeEach(resetStores);

describe("unified search", () => {
  it("guards IME composition and Windows keyCode 229 before submitting Enter", () => {
    renderSearch();
    const input = screen.getByTestId("search-input");
    expect(screen.getByTestId("search-box-wrapper")).toHaveClass("h-[40px]");
    fireEvent.compositionStart(input);
    fireEvent.change(input, { target: { value: "电影" } });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(useSearchStore.getState().committedQuery).toBe("");
    fireEvent.compositionEnd(input);
    fireEvent.keyDown(input, { key: "Enter", keyCode: 229 });
    fireEvent.keyDown(input, { key: "Enter", isComposing: true });
    expect(useSearchStore.getState().committedQuery).toBe("");
    fireEvent.keyDown(input, { key: "Enter" });
    expect(useSearchStore.getState().committedQuery).toBe("电影");
  });

  it("closes suggestions, then clears the query, then blurs on Escape", () => {
    useSearchStore.getState().hydrateHistory([{
      id: "history", environmentId: "env-default", query: "Midnight", sourceScope: "all", createdAt: 1,
    }]);
    renderSearch();
    const input = screen.getByRole("combobox");
    act(() => input.focus());
    fireEvent.change(input, { target: { value: "Mid" } });
    expect(input).toHaveAttribute("aria-expanded", "true");
    fireEvent.keyDown(input, { key: "ArrowDown" });
    expect(input).toHaveAttribute("aria-activedescendant");
    fireEvent.keyDown(input, { key: "Escape" });
    expect(input).toHaveValue("Mid");
    expect(input).toHaveAttribute("aria-expanded", "false");
    fireEvent.keyDown(input, { key: "Escape" });
    expect(input).toHaveValue("");
    expect(input).toHaveFocus();
    fireEvent.keyDown(input, { key: "Escape" });
    expect(input).not.toHaveFocus();
  });

  it("closes the source picker from its focused trigger before clearing input", async () => {
    const user = userEvent.setup();
    renderSearch();
    const input = screen.getByTestId("search-input");
    await user.type(input, "Midnight");
    const trigger = screen.getByTestId("search-source-btn");
    await user.click(trigger);
    expect(trigger).toHaveAttribute("aria-expanded", "true");
    await user.keyboard("{Escape}");
    expect(trigger).toHaveAttribute("aria-expanded", "false");
    expect(input).toHaveValue("Midnight");
  });

  it("discards unresolved responses from the previous source selection", async () => {
    enableTauri();
    const oldSlow = deferred<ReturnType<typeof itemList>>();
    const oldRetained = deferred<ReturnType<typeof itemList>>();
    const newRetained = deferred<ReturnType<typeof itemList>>();
    stubCommand("drivemby_catalog_list", () => [catalog, { ...catalog, id: "slow", name: "Slow library" }]);
    stubCommand("rexscript_list_modules", () => []);
    stubCommand("search_history_list", () => []);
    stubCommand("search_history_add", () => null);
    stubCommand("drivemby_get_latest", () => []);
    const queryItems = vi.fn()
      .mockReturnValueOnce(oldRetained.promise)
      .mockReturnValueOnce(oldSlow.promise)
      .mockReturnValueOnce(newRetained.promise);
    stubCommand("drivemby_get_items", queryItems);

    renderSearch();
    const trigger = screen.getByTestId("search-source-btn");
    const user = userEvent.setup();
    await waitFor(() => expect(trigger).toHaveTextContent("2"));
    await user.type(screen.getByTestId("search-input"), "space{Enter}");
    await waitFor(() => expect(queryItems).toHaveBeenCalledTimes(2));
    const previousSeq = useSearchStore.getState().requestSeq;

    await user.click(trigger);
    await user.click(within(screen.getByRole("dialog")).getByText("Slow library"));
    await waitFor(() => expect(queryItems).toHaveBeenCalledTimes(3));
    expect(useSearchStore.getState().requestSeq).toBeGreaterThan(previousSeq);
    expect(queryItems.mock.calls[2][0]).toMatchObject({ catalogId: catalog.id, params: { searchTerm: "space" } });
    await act(async () => newRetained.resolve(itemList(movie("New selection"))));
    expect(await screen.findByText("New selection")).toBeInTheDocument();

    await act(async () => {
      oldSlow.resolve(itemList(movie("Old removed source")));
      oldRetained.resolve(itemList(movie("Old retained source")));
    });
    expect(screen.getByText("New selection")).toBeInTheDocument();
    expect(screen.queryByText(/Old (removed|retained) source/)).not.toBeInTheDocument();
    expect(useSearchStore.getState().history[0]).toMatchObject({ sourceScope: "catalog:library" });
  });

  it("discards filter edits on Cancel without changing the committed search", async () => {
    renderSearch();
    const user = userEvent.setup();
    await user.type(screen.getByTestId("search-input"), "space{Enter}");
    const seq = useSearchStore.getState().requestSeq;
    await user.click(screen.getByTestId("search-filter-trigger"));
    const popover = screen.getByTestId("search-filter-popover");
    const fields = within(popover).getAllByRole("textbox");
    fireEvent.change(fields[fields.length - 1], { target: { value: "tmdb:603" } });
    expect(useSearchStore.getState().draftFilters.customId).toBe("tmdb:603");
    await user.click(screen.getByTestId("filter-cancel-btn"));
    expect(useSearchStore.getState()).toMatchObject({
      committedQuery: "space", committedFilters: { customId: "" },
      draftFilters: { customId: "" }, requestSeq: seq,
    });
  });

  it("applies a desktop filter selected from the portaled menu", async () => {
    renderSearch();
    const user = userEvent.setup();
    await user.click(screen.getByTestId("search-filter-trigger"));
    const popover = screen.getByTestId("search-filter-popover");
    await user.click(within(popover).getByText(t.search.filters.typeAll));
    expect(screen.getByRole("listbox")).toHaveClass("z-[90]");
    await user.click(screen.getByRole("option", { name: t.search.filters.typeMovie }));
    expect(popover).toBeVisible();
    expect(useSearchStore.getState().draftFilters.mediaType).toBe("movie");
    await user.click(within(popover).getByTestId("filter-apply-btn"));
    expect(useSearchStore.getState().committedFilters.mediaType).toBe("movie");
  });

  it("blocks saving active filters to Home when the global board lock is set", async () => {
    useEnvironmentStore.getState().hydrateBoards(environment.id, [board]);
    useAppStore.getState().applySettingEvent("interface.lockHomeBoard", true, 1);
    useSearchStore.getState().setDraftFilters({ mediaType: "movie" });
    useSearchStore.getState().commitDraftFilters();
    renderSearch();
    await userEvent.click(screen.getByTestId("search-save-filter-btn"));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(useToastStore.getState().toasts).toEqual(expect.arrayContaining([
      expect.objectContaining({ actionLabel: t.board.editor.gotoInterfaceUnlock }),
    ]));
    expect(invokeMock.mock.calls.some(([name]) => name === "board_update")).toBe(false);
  });

  it("offers a standard-search fallback when the AI module is missing", async () => {
    renderSearch();
    const user = userEvent.setup();
    await user.click(screen.getByRole("radio", { name: t.search.modeAi }));
    const card = screen.getByTestId("ai-search-missing-card");
    expect(card).toBeInTheDocument();
    await user.click(within(card).getByRole("button", { name: /standard search/i }));
    expect(screen.queryByTestId("ai-search-missing-card")).not.toBeInTheDocument();
    expect(invokeMock.mock.calls.some(([name]) => name === "rexscript_search")).toBe(false);
  });

  it("executes a prefilled person search after catalogs have loaded", async () => {
    enableTauri();
    stubCommand("drivemby_catalog_list", () => [catalog]);
    stubCommand("rexscript_list_modules", () => []);
    stubCommand("search_history_list", () => []);
    stubCommand("search_history_add", () => null);
    stubCommand("drivemby_get_items", () => itemList(movie("Ada Actor's film")));
    useSearchStore.getState().commitQuery("Ada Actor");
    renderSearch();
    expect(screen.getByTestId("search-input")).toHaveValue("Ada Actor");
    expect(await screen.findByText("Ada Actor's film")).toBeInTheDocument();
    expect(invokeMock).toHaveBeenCalledWith("drivemby_get_items", {
      catalogId: catalog.id, params: expect.objectContaining({ searchTerm: "Ada Actor" }),
    });
  });
});
