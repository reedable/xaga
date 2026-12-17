import { act, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useUnreadShortcutMembership } from "./useUnreadShortcutMembership";
import type { ShortcutNode } from "../utils/projectPinTree";

const mocks = vi.hoisted(() => ({
  countTagUnread: vi.fn(),
  listHistoryEntries: vi.fn(),
  onUnreadChanged: vi.fn(),
  onEmbeddingsChanged: vi.fn(),
  onReadingHistoryCleared: vi.fn(),
  pushError: vi.fn(),
}));
vi.mock("../platform/Platform", () => ({ usePlatform: () => mocks }));
vi.mock("./useErrorSink", () => ({ useErrorSink: () => mocks }));
vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

const node = (
  type: "tag" | "history",
  id: string,
  title: string
): ShortcutNode => ({
  reference: { type, id },
  title,
  unreadCount: 0,
  target: { title } as ShortcutNode["target"],
});
const nodes = [
  {
    reference: { type: "group", id: "g" },
    title: "Group",
    unreadCount: 0,
    children: [
      node("tag", "unread-tag", "Unread tag"),
      node("tag", "read-tag", "Read tag"),
    ],
  },
  node("history", "today", "Today"),
  node("history", "yearToDate", "YTD"),
] as ShortcutNode[];

let root: ReturnType<typeof createRoot>;
let observed: ReadonlySet<string>;
let unreadChanged: () => void;
function Observer({ enabled }: { enabled: boolean }) {
  const membership = useUnreadShortcutMembership(nodes, enabled);
  useEffect(() => {
    observed = membership;
  }, [membership]);
  return null;
}
const render = (enabled = true) =>
  act(async () => root.render(<Observer enabled={enabled} />));

beforeEach(() => {
  vi.clearAllMocks();
  vi.useFakeTimers();
  mocks.countTagUnread.mockImplementation(async (_signal, [id]: string[]) =>
    id === "unread-tag" ? 2 : 0
  );
  mocks.listHistoryEntries.mockImplementation(
    async (_signal, period: { type: string }) => ({
      entries: period.type === "today" ? [{ id: "a" }] : [],
      next: null,
    })
  );
  mocks.onUnreadChanged.mockImplementation(async (callback) => {
    unreadChanged = callback;
    return () => {};
  });
  mocks.onEmbeddingsChanged.mockResolvedValue(() => {});
  mocks.onReadingHistoryCleared.mockResolvedValue(() => {});
  root = createRoot(document.createElement("div"));
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.useRealTimers();
});

it("keeps a Tag with unread articles and a History period that lists articles", async () => {
  await render();
  expect([...observed].sort()).toEqual(["history:today", "tag:unread-tag"]);
  expect(mocks.countTagUnread).toHaveBeenCalledWith(expect.anything(), [
    "unread-tag",
  ]);
});

it("recounts when an article's read status changes", async () => {
  await render();
  mocks.countTagUnread.mockImplementation(async (_signal, [id]: string[]) =>
    id === "read-tag" ? 1 : 0
  );
  await act(async () => {
    unreadChanged();
    await vi.advanceTimersByTimeAsync(400);
  });
  expect(observed.has("tag:read-tag")).toBe(true);
  expect(observed.has("tag:unread-tag")).toBe(false);
});

it("queries nothing while the unread filter is off", async () => {
  await render(false);
  expect(observed.size).toBe(0);
  expect(mocks.countTagUnread).not.toHaveBeenCalled();
  expect(mocks.listHistoryEntries).not.toHaveBeenCalled();
});
