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
async function openSection(page: Page, section: string, scenario?: string) {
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
  await page.goto(scenario ? `/?scenario=${scenario}` : "/");
  await waitForCaptureReady(page);
  await control(page, "button", `sidebar-${section}-toggle`).click();
  const list = control(page, "list", `sidebar-${section}-list`);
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
    const list = await openSection(page, "topics", "sidebar-height");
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

  for (const { section, scenario } of [
    { section: "feeds", scenario: "refresh-many-failures" },
    { section: "sites", scenario: undefined },
    { section: "tags", scenario: undefined },
    { section: "history", scenario: undefined },
  ])
    test(`rows glide in ${section}`, async ({ page }) => {
      // History appears once visits are recorded.
      await page.addInitScript(() =>
        localStorage.setItem("capture-reading-history", "true")
      );
      const list = await openSection(page, section, scenario);
      const rows = list.getByRole("listitem");
      expect(await rows.count()).toBeGreaterThan(1);
      const name = (await rows
        .last()
        .locator(".MuiListItemText-primary")
        .textContent())!;
      await filterTo(page, name);
      await expect
        .poll(async () =>
          (await readMoves(page)).some((move) => move.name.includes(name))
        )
        .toBe(true);
    });
});

test("rows move at once when the user prefers reduced motion", async ({
  page,
}) => {
  const list = await openSection(page, "topics", "sidebar-height");
  await filterTo(page, "Collection 05");
  await expect(list.getByRole("listitem")).toHaveCount(1);
  expect(await readMoves(page)).toEqual([]);
});

for (const reducedMotion of ["no-preference", "reduce"] as const) {
  test(`renaming a Favorites folder rearranges folders with ${reducedMotion} motion`, async ({
    page,
  }) => {
    await page.emulateMedia({ reducedMotion });
    await page.goto("/?scenario=favorite-destination");
    await waitForCaptureReady(page);
    const headings = page.locator("[data-group-heading]");
    const personal = page.locator('[data-group-heading="personal"]');
    await expect(headings.first()).toHaveAttribute(
      "data-group-heading",
      "personal"
    );
    // Collects the folders that are drawn away from their place in any frame.
    await page.evaluate(() => {
      const moved = new Set<string>();
      Object.assign(window, { movedFolders: moved });
      const sample = () => {
        for (const heading of document.querySelectorAll<HTMLElement>(
          "[data-group-heading]"
        ))
          if (new DOMMatrix(getComputedStyle(heading).transform).m42 !== 0)
            moved.add(heading.dataset.groupHeading!);
        requestAnimationFrame(sample);
      };
      sample();
    });
    const readMoved = () =>
      page.evaluate(() =>
        [
          ...(window as unknown as { movedFolders: Set<string> }).movedFolders,
        ].sort()
      );
    expect(await readMoved()).toEqual([]);

    await personal.click({ button: "right" });
    await page.getByTestId("rename-group").click();
    const dialog = page.getByRole("dialog");
    await dialog.getByRole("textbox").fill("Zebra");
    await page.keyboard.press("Enter");
    await expect(dialog).toBeHidden();
    await expect(headings.last()).toHaveAttribute(
      "data-group-heading",
      "personal"
    );
    if (reducedMotion === "reduce") expect(await readMoved()).toEqual([]);
    else
      await expect
        .poll(readMoved)
        .toEqual(["literal", "notes-one", "notes-two", "personal", "work"]);
    await expect(personal).toHaveCSS("transform", "none");
  });
}
