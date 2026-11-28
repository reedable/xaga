import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Annotation, Entry, Topic } from "../../types";
import { TopicMembership } from "./TopicMembership";

const mocks = vi.hoisted(() => ({
  readOnly: false,
  hasLoaded: true,
  topics: [] as Topic[],
  createTopicWithMember: vi.fn(),
  setPin: vi.fn(),
  listEntryTopics: vi.fn(async () => [] as string[]),
  addTopicEntity: vi.fn(),
  removeTopicEntity: vi.fn(),
  rankTopicsRelatedToEntity: vi.fn(),
  searchSimilarTopics: vi.fn(async () => [] as Topic[]),
  selectTopic: vi.fn(),
  pushError: vi.fn(),
}));

vi.mock("../../hooks/useLibraryReadOnly", () => ({
  useLibraryReadOnly: () => mocks.readOnly,
}));
vi.mock("../../providers/PinsContext", () => ({
  usePins: () => ({ tree: [], setPin: mocks.setPin }),
}));
vi.mock("../../hooks/useTopics", () => ({
  useTopics: () => mocks,
}));
vi.mock("../../hooks/useEmbeddingStartupState", () => ({
  useEmbeddingStartupState: () => "unavailable",
}));
vi.mock("../../platform/Platform", () => ({
  usePlatform: () => mocks,
}));
vi.mock("../../hooks/useRouter", () => ({
  default: () => ({ selectTopic: mocks.selectTopic }),
}));
vi.mock("../../hooks/useErrorSink", () => ({
  useErrorSink: () => ({ pushError: mocks.pushError }),
}));
vi.mock("framer-motion", () => ({
  motion: (Component: React.ElementType) =>
    function MotionComponent(props: Record<string, unknown>) {
      const componentProps = { ...props };
      delete componentProps.layout;
      delete componentProps.transition;
      return <Component {...componentProps} />;
    },
}));

vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);

let root: ReturnType<typeof createRoot>;
let container: HTMLDivElement;

const click = async (element: Element) => {
  await act(async () =>
    element.dispatchEvent(new MouseEvent("click", { bubbles: true }))
  );
};

const setInput = async (input: Element, value: string) => {
  await act(async () => {
    Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      "value"
    )!.set!.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
};

const topic = (id: string, title: string): Topic => ({
  __kind: "topic",
  id,
  title,
  createdAt: "2026-01-01T00:00:00Z",
  entryCount: 0,
  unreadCount: 0,
  isPinned: false,
  members: [],
});

beforeEach(() => {
  vi.clearAllMocks();
  mocks.topics = [];
  mocks.readOnly = false;
  mocks.hasLoaded = true;
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  document.body.innerHTML = "";
});

it("offers inline topic creation when no topics exist", async () => {
  await act(async () => root.render(<TopicMembership entity={article} />));

  const createAction = [...document.body.querySelectorAll("button")].find(
    (button) => button.getAttribute("data-testid") === "create-topic"
  )!;
  await click(createAction);

  const title = document.body.querySelector(
    "input[required]"
  ) as HTMLInputElement;
  expect(title.value).toBe("");
  expect(document.querySelector("textarea")).not.toBeNull();
  expect(
    document.querySelector('[data-testid="topic-similarity"]')
  ).not.toBeNull();
  const destination = document.querySelector<HTMLSelectElement>(
    '[data-testid="shortcut-location"]'
  )!;
  expect(destination).not.toBeNull();

  const created = topic("new", "First topic");
  mocks.createTopicWithMember.mockResolvedValueOnce(created);
  await setInput(title, "First topic");
  await act(() => {
    destination.value = "root";
    destination.dispatchEvent(new Event("change", { bubbles: true }));
  });
  await click(
    [...document.body.querySelectorAll("button")].find(
      (button) => button.getAttribute("data-testid") === "confirm-create-topic"
    )!
  );
  expect(mocks.createTopicWithMember).toHaveBeenCalledWith(
    {
      title: "First topic",
      description: "",
      threshold: 0.8,
    },
    article
  );
  expect(mocks.setPin).toHaveBeenCalledWith(
    { type: "topic", id: "new" },
    true,
    { parent: null, moveExisting: true }
  );

  mocks.listEntryTopics.mockResolvedValueOnce(["new"]);
  mocks.topics = [created];
  await act(async () => root.render(<TopicMembership entity={article} />));
  expect(
    (document.body.querySelector('input[type="checkbox"]') as HTMLInputElement)
      .checked
  ).toBe(true);
});

it("saves once when inline creation is confirmed twice", async () => {
  const existing = topic("existing", "First topic");
  const created = topic("new", existing.title);
  mocks.searchSimilarTopics.mockResolvedValueOnce([existing]);
  mocks.createTopicWithMember.mockResolvedValueOnce(created);
  await act(async () => root.render(<TopicMembership entity={article} />));
  await click(container.querySelector('[data-testid="create-topic"]')!);
  await setInput(
    container.querySelector('[name="topic-title"]')!,
    existing.title
  );
  await click(container.querySelector('[data-testid="confirm-create-topic"]')!);
  expect(mocks.createTopicWithMember).not.toHaveBeenCalled();

  const confirmation = document.querySelector<HTMLButtonElement>(
    '[data-testid="create-topic-anyway"]'
  )!;
  await act(async () => {
    confirmation.click();
    confirmation.click();
  });

  expect(mocks.createTopicWithMember).toHaveBeenCalledOnce();
  expect(container.querySelector('[name="topic-title"]')).toBeNull();
});

it("keeps the draft and its pending check during a membership refresh", async () => {
  const existing = topic("existing", "Existing");
  mocks.topics = [existing];
  let finishCheck!: (matches: Topic[]) => void;
  mocks.searchSimilarTopics.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finishCheck = resolve;
      })
  );
  await act(async () => root.render(<TopicMembership entity={article} />));
  await setInput(
    container.querySelector('[data-testid="filter-topics"] input')!,
    "New draft"
  );
  await click(container.querySelector('[data-testid="create-topic"]')!);
  const titleInput = () =>
    container.querySelector<HTMLInputElement>('[name="topic-title"]');
  await setInput(titleInput()!, existing.title);
  await click(container.querySelector('[data-testid="confirm-create-topic"]')!);
  expect(mocks.searchSimilarTopics).toHaveBeenCalledOnce();

  let finishRefresh!: (ids: string[]) => void;
  mocks.listEntryTopics.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finishRefresh = resolve;
      })
  );
  mocks.topics = [existing, topic("other", "Another Topic")];
  await act(async () => root.render(<TopicMembership entity={article} />));

  expect(titleInput()?.value).toBe(existing.title);
  expect(
    container.querySelector<HTMLButtonElement>(
      '[data-testid="confirm-create-topic"]'
    )?.disabled
  ).toBe(true);
  await act(async () => finishRefresh([]));
  await act(async () => finishCheck([existing]));
  expect(
    document.querySelector('[data-testid="similar-topics-warning"]')
  ).not.toBeNull();
  expect(mocks.createTopicWithMember).not.toHaveBeenCalled();
});

it("prefills an inline topic title from a trimmed no-match filter", async () => {
  mocks.topics = [topic("existing", "Existing")];
  await act(async () => root.render(<TopicMembership entity={article} />));

  const filter = document.body.querySelector(
    '[data-testid="filter-topics"] input'
  )!;
  await setInput(filter, "  New topic  ");

  const createAction = [...document.body.querySelectorAll("button")].find(
    (button) => button.getAttribute("data-testid") === "create-topic"
  )!;
  await click(createAction);
  expect(
    (document.body.querySelector("input[required]") as HTMLInputElement).value
  ).toBe("New topic");
});

const article = {
  __kind: "entry",
  id: "parent-article",
  title: "Article",
  createdAt: "2026-01-01",
  url: "https://example.org",
} as Entry;

it("edits article memberships inline and preserves checked state after a failed mutation", async () => {
  mocks.topics = [topic("one", "One")];
  mocks.addTopicEntity
    .mockResolvedValueOnce(undefined)
    .mockResolvedValueOnce(mocks.topics[0]);
  mocks.removeTopicEntity.mockResolvedValue(mocks.topics[0]);
  await act(async () => root.render(<TopicMembership entity={article} />));
  const row = () => container.querySelector('[role="checkbox"]')!;
  expect(row().getAttribute("aria-checked")).toBe("false");
  await click(row());
  expect(row().getAttribute("aria-checked")).toBe("false");
  await click(row());
  expect(mocks.addTopicEntity).toHaveBeenLastCalledWith("one", article);
  expect(row().getAttribute("aria-checked")).toBe("true");
  await click(row());
  expect(mocks.removeTopicEntity).toHaveBeenCalledWith("one", "parent-article");
  expect(row().getAttribute("aria-checked")).toBe("false");
  expect(document.querySelector('[role="dialog"]')).toBeNull();
});

it("allows read-only membership inspection without enabling assignment or creation", async () => {
  mocks.readOnly = true;
  mocks.topics = [topic("one", "One")];
  mocks.listEntryTopics.mockResolvedValueOnce(["one"]);
  await act(async () => root.render(<TopicMembership entity={article} />));
  const row = container.querySelector('[role="checkbox"]')!;
  expect(row.getAttribute("aria-checked")).toBe("true");
  expect(row.getAttribute("aria-disabled")).toBe("true");
  await click(row);
  expect(mocks.removeTopicEntity).not.toHaveBeenCalled();
  mocks.topics = [];
  await act(async () => root.render(<TopicMembership entity={article} />));
  const create = [...container.querySelectorAll("button")].find(
    (button) => button.getAttribute("data-testid") === "create-topic"
  )!;
  expect(create.disabled).toBe(true);
});

it("does not apply a late membership mutation to a different article", async () => {
  mocks.topics = [topic("one", "One")];
  let finish!: (value: Topic) => void;
  mocks.addTopicEntity.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finish = resolve;
      })
  );
  await act(async () => root.render(<TopicMembership entity={article} />));
  await click(container.querySelector('[role="checkbox"]')!);
  await act(async () =>
    root.render(<TopicMembership entity={{ ...article, id: "other" }} />)
  );
  await act(async () => {
    finish(mocks.topics[0]);
  });
  expect(
    container.querySelector('[role="checkbox"]')?.getAttribute("aria-checked")
  ).toBe("false");
});

it("adds and removes the Annotation itself as a typed Topic member", async () => {
  const annotation = {
    __kind: "annotation",
    id: "annotation",
    reference: article.id,
    title: "Passage",
  } as Annotation;
  mocks.topics = [topic("one", "One")];
  mocks.addTopicEntity.mockResolvedValue(mocks.topics[0]);
  mocks.removeTopicEntity.mockResolvedValue(mocks.topics[0]);
  await act(async () => root.render(<TopicMembership entity={annotation} />));
  await click(container.querySelector('[role="checkbox"]')!);
  expect(mocks.addTopicEntity).toHaveBeenLastCalledWith("one", annotation);
  await click(container.querySelector('[role="checkbox"]')!);
  expect(mocks.removeTopicEntity).toHaveBeenLastCalledWith("one", "annotation");
});

it("shows loading instead of topic creation until the first list arrives", async () => {
  mocks.hasLoaded = false;
  await act(async () => root.render(<TopicMembership entity={article} />));
  expect(container.querySelector('[role="status"]')?.textContent).toMatch(/\S/);
  expect(container.querySelector('[data-testid="create-topic"]')).toBeNull();
  mocks.topics = [topic("one", "One")];
  mocks.hasLoaded = true;
  await act(async () => root.render(<TopicMembership entity={article} />));
  expect(container.querySelector('[role="status"]')).toBeNull();
  expect(container.textContent).toContain("One");
  expect(container.querySelector('[data-testid="create-topic"]')).toBeNull();
});

it("offers creation only once loading confirms an empty library", async () => {
  mocks.hasLoaded = false;
  await act(async () => root.render(<TopicMembership entity={article} />));
  expect(container.querySelector('[data-testid="create-topic"]')).toBeNull();
  mocks.hasLoaded = true;
  await act(async () => root.render(<TopicMembership entity={article} />));
  expect(container.querySelector('[role="status"]')).toBeNull();
  expect(
    container.querySelector('[data-testid="create-topic"]')
  ).not.toBeNull();
});

it("shows unavailable memberships instead of unchecked topics, and supports retry", async () => {
  mocks.topics = [topic("existing", "Existing fixture topic")];
  mocks.listEntryTopics.mockResolvedValueOnce(undefined as unknown as string[]);
  await act(async () => root.render(<TopicMembership entity={article} />));
  expect(
    container.querySelector('[role="alert"]')?.textContent?.trim()
  ).toBeTruthy();
  expect(container.querySelector('[role="checkbox"]')).toBeNull();
  mocks.listEntryTopics.mockResolvedValueOnce(["existing"]);
  await click(
    container.querySelector('[data-testid="retry-topic-memberships"]')!
  );
  expect(container.querySelector('[role="alert"]')).toBeNull();
  expect(
    container.querySelector('[role="checkbox"]')?.getAttribute("aria-checked")
  ).toBe("true");
});
