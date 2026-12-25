import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import MissingFavorite from "./MissingFavorite";
import TopicsContext from "../../providers/TopicsContext";
const mocks = vi.hoisted(() => ({
  readOnly: false,
  setFavorite: vi.fn().mockResolvedValue(undefined),
  refreshFavorites: vi.fn().mockResolvedValue(undefined),
  pushError: vi.fn(),
  readTopic: vi.fn(),
  listTopics: vi.fn(),
  listFeeds: vi.fn(),
  readEntry: vi.fn(),
  readTagStatus: vi.fn(),
}));
vi.mock("../../providers/FavoritesContext", () => ({
  useFavorites: () => mocks,
}));
vi.mock("../../platform/Platform", () => ({ usePlatform: () => mocks }));
vi.mock("../../hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => mocks.readOnly,
}));
vi.mock("../../hooks/useErrorSink", () => ({ useErrorSink: () => mocks }));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
let root: ReturnType<typeof createRoot>;
function mount() {
  const container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  return container;
}
function button(label: string) {
  return [...document.querySelectorAll<HTMLButtonElement>("button")].find(
    (button) => button.getAttribute("data-testid") === label
  )!;
}
afterEach(async () => {
  if (root) await act(async () => root.unmount());
  document.body.innerHTML = "";
  mocks.readOnly = false;
  vi.clearAllMocks();
});
it("keeps initial loading as a skeleton and hides target IDs in the compact error row", async () => {
  const container = mount();
  const render = (hasLoaded: boolean) => (
    <TopicsContext.Provider
      value={{
        topics: [],
        favoriteTopicIds: ["pending"],
        hasLoaded,
        setTopics: vi.fn(),
      }}
    >
      <MissingFavorite target={{ type: "topic", id: "pending" }} />
    </TopicsContext.Provider>
  );
  await act(async () => root.render(render(false)));
  expect(container.querySelector('[aria-busy="true"]')).not.toBeNull();
  expect(container.querySelector("button")).toBeNull();
  await act(async () => root.render(render(true)));
  expect(
    container.querySelector('[data-testid="unavailable-favorite"]')
  ).not.toBeNull();
  expect(container.textContent).not.toContain("pending");
  expect(container.querySelector('[aria-busy="true"]')).toBeNull();
});
it("opens details with keyboard-focusable actions and removes only the favorite", async () => {
  const container = mount();
  const target = { type: "topic" as const, id: "lost" };
  await act(async () => root.render(<MissingFavorite target={target} />));
  const row = container.querySelector<HTMLElement>('[role="button"]')!;
  await act(async () => row.focus());
  expect(document.activeElement).toBe(row);
  await act(async () => row.click());
  expect(document.querySelector('[role="dialog"]')!.textContent).toContain(
    "topic: lost"
  );
  expect(
    document.querySelector('[role="dialog"][aria-describedby]')
  ).not.toBeNull();
  await act(async () => button("remove-favorite").click());
  expect(mocks.setFavorite).toHaveBeenCalledWith(target, false);
});
it("allows retry in read-only libraries and displays the safe read error", async () => {
  const container = mount();
  mocks.readOnly = true;
  mocks.readTopic.mockRejectedValue({
    code: "topic:malformed",
    message: "fixture-topic-read-error",
    detail: "SECRET",
  });
  await act(async () =>
    root.render(<MissingFavorite target={{ type: "topic", id: "broken" }} />)
  );
  await act(async () =>
    container.querySelector<HTMLElement>('[role="button"]')!.click()
  );
  expect(button("remove-favorite").disabled).toBe(true);
  expect(button("retry").disabled).toBe(false);
  await act(async () => button("retry").click());
  expect(mocks.readTopic).toHaveBeenCalledWith(
    expect.any(AbortSignal),
    "broken"
  );
  expect(document.body.textContent).toContain("fixture-topic-read-error");
  expect(document.body.textContent).not.toContain("SECRET");
  expect(mocks.setFavorite).not.toHaveBeenCalled();
});
it("refreshes shared Topics on successful retry", async () => {
  const container = mount();
  const setTopics = vi.fn();
  const results = [{ id: "restored" }];
  mocks.readTopic.mockResolvedValue(results[0]);
  mocks.listTopics.mockResolvedValue(results);
  await act(async () =>
    root.render(
      <TopicsContext.Provider
        value={{
          topics: [],
          hasLoaded: true,
          favoriteTopicIds: [],
          setTopics,
        }}
      >
        <MissingFavorite target={{ type: "topic", id: "restored" }} />
      </TopicsContext.Provider>
    )
  );
  await act(async () =>
    container.querySelector<HTMLElement>('[role="button"]')!.click()
  );
  await act(async () => button("retry").click());
  expect(setTopics).toHaveBeenCalledWith(results);
});
it("retries a Tag against the current Tag definitions", async () => {
  const container = mount();
  await act(async () =>
    root.render(<MissingFavorite target={{ type: "tag", id: "lost" }} />)
  );
  await act(async () =>
    container.querySelector<HTMLElement>('[role="button"]')!.click()
  );
  const status = () => document.querySelector('[role="status"]')!.textContent;
  const snapshot = { tags: [], renaming: [], deleting: [], merging: [] };

  mocks.readTagStatus.mockRejectedValueOnce({
    code: "tags:invalid-store",
    message: "fixture-tag-read-error",
  });
  await act(async () => button("retry").click());
  expect(status()).toBe("fixture-tag-read-error");

  mocks.readTagStatus.mockResolvedValueOnce({
    ...snapshot,
    tags: [{ id: "other", title: "Other", __kind: "tag" }],
  });
  await act(async () => button("retry").click());
  expect(status()).toBe("We can’t find this tag.");

  mocks.readTagStatus.mockResolvedValueOnce({
    ...snapshot,
    tags: [{ id: "lost", title: "Found", __kind: "tag" }],
  });
  await act(async () => button("retry").click());
  await vi.waitFor(() =>
    expect(document.querySelector('[role="dialog"]')).toBeNull()
  );
  expect(mocks.readTagStatus).toHaveBeenCalledTimes(3);
});
it("opens favorite details from the responsive header", async () => {
  const { default: MissingFavoritesButton } =
    await import("./MissingFavoritesButton");
  const container = mount();
  await act(async () =>
    root.render(
      <MissingFavoritesButton targets={[{ type: "feed", id: "lost-feed" }]} />
    )
  );
  await act(async () => container.querySelector("button")!.click());
  await act(async () =>
    document
      .querySelector<HTMLElement>('[role="dialog"] [role="button"]')!
      .click()
  );
  expect(document.body.textContent).toContain("feed: lost-feed");
  expect(button("retry")).toBeTruthy();
});
