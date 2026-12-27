import { act, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { PlatformContext, type Platform } from "../platform/Platform";
import type { Entry, Feed } from "../types";
import formatByline from "../utils/formatByline";
import { AddressBar } from "./AddressBar";
import EditFeedDialog from "./dialogs/EditFeedDialog";
import FeedRefreshFailuresDialog from "./dialogs/FeedRefreshFailuresDialog";
import ErrorConsole from "./ErrorConsole";
import { EntityListRow } from "./list/EntityListRow";

vi.mock("../hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => false,
}));
vi.mock("../hooks/useErrorSink", () => ({
  useErrorSink: () => ({ pushError: vi.fn() }),
}));
vi.mock("../providers/FavoritesContext", () => ({
  useFavorites: () => ({ tree: [], setFavorite: vi.fn() }),
}));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

const hostile = "On &lt;canvas&gt;\u202E<script>steal()</script>\u200B";
const shown = "On <canvas>";

let root: ReturnType<typeof createRoot>;
beforeEach(() => {
  root = createRoot(document.body.appendChild(document.createElement("div")));
});
afterEach(async () => {
  await act(async () => root.unmount());
  document.body.innerHTML = "";
});
const render = (node: ReactNode) => act(async () => root.render(node));

it("cleans an article title and website in a list", async () => {
  const entry = {
    __kind: "entry",
    id: "a",
    title: hostile,
    url: "https://example.com/a",
    createdAt: "2026-01-01",
  } as Entry;
  await render(
    <EntityListRow
      entity={entry}
      selected={false}
      tabIndex={0}
      rowRef={null}
      onKeyDown={() => {}}
      onClick={() => {}}
    />
  );
  expect(document.querySelector(".MuiListItemText-primary")?.textContent).toBe(
    shown
  );
  const spoofed: Entry = { ...entry, url: "https://exam\u202Eple.com/" };
  expect(formatByline(spoofed)).not.toContain("\u202E");
});

it("cleans Feed titles in failures and the Error Console", async () => {
  await render(
    <FeedRefreshFailuresDialog
      failures={[
        { id: "f", title: hostile, code: "app:error", message: "No" } as never,
      ]}
      onClose={() => {}}
    />
  );
  expect(document.querySelector("li h3")?.textContent).toBe(shown);

  const platform = {
    onErrorConsoleChanged: async () => () => {},
    readErrorConsole: async () => ({
      revision: 1,
      selectedId: null,
      groups: [
        {
          id: "one",
          message: "m",
          feedFailure: { id: "f", title: hostile },
          firstAt: 1,
          lastAt: 1,
          count: 1,
        },
      ],
    }),
  } as unknown as Platform;
  await render(
    <PlatformContext.Provider value={platform}>
      <ErrorConsole />
    </PlatformContext.Provider>
  );
  expect(document.querySelector("[data-error-group] p")?.textContent).toBe(
    shown
  );
});

it("shows and opens the same address", async () => {
  const navigate = vi.fn();
  await render(
    <AddressBar url={"https://example.com/a\u202Eb"} onNavigate={navigate} />
  );
  const input = document.querySelector("input")!;
  expect(input.value).toBe("https://example.com/a%E2%80%AEb");
  await act(async () => {
    input.focus();
    input.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Enter", bubbles: true })
    );
  });
  expect(navigate).toHaveBeenCalledExactlyOnceWith(
    "https://example.com/a%E2%80%AEb"
  );
});

it.each([
  ["nothing when nothing changes", null],
  ["another setting with the title as it was", "reader"],
])("cleans Edit Feed, and saves %s", async (_, articleView) => {
  const feed = {
    __kind: "feed",
    id: "f",
    title: hostile,
    summary: hostile,
    url: "https://example.com/feed",
    articleView: null,
  } as unknown as Feed;
  const update = vi.fn(async () => feed);
  await render(
    <EditFeedDialog
      open
      feed={feed}
      onClose={() => {}}
      onAdd={vi.fn()}
      onUpdateSettings={update}
      onSaved={async () => {}}
      onDelete={async () => {}}
    />
  );
  const name = document.querySelector<HTMLInputElement>(
    "form input:not([data-testid] input)"
  )!;
  expect(name.value).toBe(shown);
  expect(document.querySelector('[role="group"]')?.textContent).toBe(shown);

  const submit = () =>
    act(async () =>
      document
        .querySelector("form")!
        .dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }))
    );
  if (!articleView) {
    await submit();
    expect(update).not.toHaveBeenCalled();
    return;
  }
  const view = document.querySelector<HTMLInputElement>(
    'input[name="feed-article-view"]'
  )!;
  await act(async () => {
    Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      "value"
    )!.set!.call(view, articleView);
    view.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await submit();
  expect(update).toHaveBeenCalledExactlyOnceWith("f", hostile, articleView);
});
