import { beforeEach, expect, it, vi } from "vitest";
import { getViewState, setViewState } from "../../storage/viewState";
import { readStartupView, saveStartupView } from "./startupViewSnapshot";

vi.mock("../../storage/viewState", () => ({
  getViewState: vi.fn(),
  setViewState: vi.fn(),
}));

const first = "/private/first/Library";
const second = "/private/second/Library";
const snapshot = {
  collection: { kind: "all" as const },
  filter: "all" as const,
  text: "",
  filterTagIds: [],
  rows: [],
};

beforeEach(() => {
  vi.resetAllMocks();
  const storage = new Map<string, unknown>();
  vi.mocked(getViewState).mockImplementation(
    async (key) => storage.get(key) as never
  );
  vi.mocked(setViewState).mockImplementation(async (key, value) => {
    storage.set(key, structuredClone(value));
  });
});

it("replaces a library's last view and keeps same-name libraries independent", async () => {
  await saveStartupView(first, snapshot);
  expect(await readStartupView(second)).toBeUndefined();
  await saveStartupView(second, { ...snapshot, filter: "saved" });
  await saveStartupView(first, { ...snapshot, text: "news" });
  expect(await readStartupView(first)).toMatchObject({
    filter: "all",
    text: "news",
  });
  expect(await readStartupView(second)).toMatchObject({
    filter: "saved",
    text: "",
  });
});

it("treats malformed, missing, and unreadable data as a cache miss", async () => {
  expect(await readStartupView(first)).toBeUndefined();
  vi.mocked(getViewState).mockResolvedValueOnce({
    ...snapshot,
    anchor: "missing",
  });
  expect(await readStartupView(first)).toBeUndefined();
  vi.mocked(getViewState).mockRejectedValueOnce(new Error("read failed"));
  expect(await readStartupView(first)).toBeUndefined();
  vi.mocked(setViewState).mockRejectedValueOnce(new Error("write failed"));
  await expect(saveStartupView(first, snapshot)).resolves.toBeUndefined();
});
