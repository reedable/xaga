import type { Page } from "@playwright/test";
import {
  closeTagMatches,
  control,
  expect,
  libraryFilter,
  scrollSidebarList,
  test,
  waitForCaptureReady,
} from "./fixtures";

/** Records each row animation that starts, without changing it. */
async function openTopics(page: Page) {
  await page.addInitScript(() => {
    const moves: { name: string; from: string }[] = [];
    const animate = Element.prototype.animate;
    Element.prototype.animate = function (keyframes, options) {
      if (this.matches("[data-item-index]"))
        moves.push({
          name: this.textContent ?? "",
          from: String((keyframes as Keyframe[])[0].transform),
        });
      return animate.call(this, keyframes, options);
    };
    Object.assign(window, { rowMoves: moves });
  });
  await page.goto("/?scenario=sidebar-height");
  await waitForCaptureReady(page);
  await control(page, "button", "sidebar-topics-toggle").click();
  const list = control(page, "list", "sidebar-topics-list");
  await expect(list.getByRole("button").first()).toBeVisible();
  return list;
}

const readMoves = (page: Page) =>
  page.evaluate(
    () =>
      (window as unknown as { rowMoves: { name: string; from: string }[] })
        .rowMoves
  );

async function filterTo(page: Page, text: string) {
  await libraryFilter(page).fill(text);
  await closeTagMatches(page);
}

test.describe("with motion", () => {
  test.use({ reducedMotion: "no-preference" });

  test("rows glide when the list changes, and not when it scrolls", async ({
    page,
  }) => {
    const list = await openTopics(page);
    const row = list.getByRole("button", { name: "Collection 05" });
    await expect(row).toBeInViewport();
    await scrollSidebarList(page, "topics", "bottom");
    await expect(
      list.getByRole("button", { name: "Collection 79" })
    ).toBeInViewport();
    await scrollSidebarList(page, "topics", "top");
    await expect(row).toBeInViewport();
    expect(await readMoves(page)).toEqual([]);

    // The fifth row takes the first place, so it starts below it.
    await filterTo(page, "Collection 05");
    await expect(list.getByRole("listitem")).toHaveCount(1);
    await expect
      .poll(async () =>
        (await readMoves(page)).some(
          ({ name, from }) =>
            name.includes("Collection 05") && /^translateY\(\d/.test(from)
        )
      )
      .toBe(true);
    // The offset is gone once the row arrives.
    await expect
      .poll(() =>
        list.evaluate(
          (element) => element.getAnimations({ subtree: true }).length
        )
      )
      .toBe(0);
  });
});

test("rows move at once when the user prefers reduced motion", async ({
  page,
}) => {
  const list = await openTopics(page);
  await filterTo(page, "Collection 05");
  await expect(list.getByRole("listitem")).toHaveCount(1);
  expect(await readMoves(page)).toEqual([]);
});
