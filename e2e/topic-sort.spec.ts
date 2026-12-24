import type { Page } from "@playwright/test";
import {
  control,
  expect,
  selectFilter,
  setSidebarVisible,
  startCapture,
  test,
} from "./fixtures";

const sortButton = (page: Page) => control(page, "button", "topic-sort");
const choice = (page: Page, sort: "similarity" | "timestamp") =>
  control(page, "menuitemradio", `topic-sort-${sort}`);

async function openTopic(page: Page) {
  await startCapture(page, "dark", "topic-matches");
  await selectFilter(page, "all");
  await control(page, "button", "sidebar-topics-toggle").click();
  await control(page, "list", "sidebar-topics-list")
    .getByRole("button", { name: "Everyday discoveries", exact: true })
    .click();
  await expect(sortButton(page)).toBeVisible();
}

/** Wait for the heading and the selector to finish trading places. */
async function showSidebar(page: Page, visible: boolean) {
  await setSidebarVisible(page, visible);
  await expect(sortButton(page)).toHaveCount(1);
  await expect(control(page, "combobox", "collection-selector")).toHaveCount(
    visible ? 0 : 1
  );
}

for (const sidebar of [true, false]) {
  const state = sidebar ? "shown" : "hidden";

  test(`the sort menu orders a Topic with the Sidebar ${state}`, async ({
    page,
  }) => {
    await openTopic(page);
    await showSidebar(page, sidebar);
    const headings = page
      .getByTestId("entity-list-scroller")
      .getByRole("heading", { level: 3 });
    await expect(headings).toHaveCount(0);

    await sortButton(page).click();
    await expect(choice(page, "similarity")).toBeChecked();
    await expect(choice(page, "timestamp")).not.toBeChecked();
    await choice(page, "timestamp").click();
    await expect(page.getByRole("menu")).toHaveCount(0);
    await expect(headings).toHaveCount(1);

    // The keyboard opens the menu on the current sort and returns to the button.
    await expect(sortButton(page)).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(choice(page, "timestamp")).toBeChecked();
    await expect(choice(page, "timestamp")).toBeFocused();
    await page.keyboard.press("ArrowUp");
    await expect(choice(page, "similarity")).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(headings).toHaveCount(0);
    await expect(sortButton(page)).toBeFocused();
    await page.keyboard.press("Enter");
    await page.keyboard.press("Escape");
    await expect(page.getByRole("menu")).toHaveCount(0);
    await expect(sortButton(page)).toBeFocused();
  });

  for (const rootSize of [16, 20]) {
    test(`the sort button fits the minimum list width with the Sidebar ${state} at root size ${rootSize}`, async ({
      page,
    }, testInfo) => {
      await page.setViewportSize({ width: 1200, height: 720 });
      await openTopic(page);
      await showSidebar(page, sidebar);
      await page.evaluate((size) => {
        document.documentElement.style.fontSize = `${size}px`;
      }, rootSize);
      const column = page.locator("#entity-list-column");
      await expect
        .poll(async () => (await column.boundingBox())!.width / rootSize)
        .toBeCloseTo(20, 1);

      const sort = (await sortButton(page).boundingBox())!;
      const edit = (await control(
        page,
        "button",
        "edit-collection"
      ).boundingBox())!;
      // The buttons touch inside one capsule, which has only its own buttons.
      expect(edit.x).toBeCloseTo(sort.x + sort.width, 0);
      const group = sortButton(page).locator(
        "xpath=ancestor::*[@data-toolbar-group]"
      );
      await expect(group.getByTestId("edit-collection")).toHaveCount(1);
      await expect(group.getByRole("button")).toHaveCount(2);
      expect(sort.y).toBeCloseTo(edit.y, 0);
      expect(sort.width).toBeCloseTo(edit.width, 0);

      if (sidebar) {
        // A title too long for the row gives way to the buttons.
        const title = page
          .getByTestId("entity-list-header")
          .getByTestId("all-items");
        await title.evaluate((node) => {
          node.textContent = "A very long Topic title ".repeat(6);
        });
        const box = (await title.boundingBox())!;
        const after = (await sortButton(page).boundingBox())!;
        expect(after.x).toBeCloseTo(sort.x, 0);
        expect(box.x + box.width).toBeLessThanOrEqual(after.x + 0.5);
      } else {
        const reserved = (await page
          .getByTestId("traffic-light-spacer")
          .boundingBox())!;
        // The library's buttons come first, in a capsule of their own.
        const add = (await control(
          page,
          "button",
          "sidebar-add"
        ).boundingBox())!;
        const toggle = (await control(
          page,
          "button",
          "sidebar-toggle"
        ).boundingBox())!;
        expect(add.x).toBeGreaterThanOrEqual(reserved.x + reserved.width);
        expect(add.y).toBeCloseTo(edit.y, 0);
        // The two capsules stand side by side.
        expect(sort.x - (toggle.x + toggle.width)).toBeCloseTo(rootSize / 2, 0);
      }

      // Nothing covers the button, including the titlebar's drag surface.
      expect(
        await sortButton(page).evaluate((element) => {
          const box = element.getBoundingClientRect();
          return [0.2, 0.5, 0.8].every((y) =>
            element.contains(
              document.elementFromPoint(
                box.x + box.width / 2,
                box.y + box.height * y
              )
            )
          );
        })
      ).toBe(true);

      await sortButton(page).click();
      const image = testInfo.outputPath(`topic-sort-${state}-${rootSize}.png`);
      await page.screenshot({ path: image });
      await testInfo.attach("topic-sort", {
        path: image,
        contentType: "image/png",
      });
    });
  }
}

test("the first row follows the header as in a list without a sort button", async ({
  page,
}) => {
  await openTopic(page);
  const gap = async () => {
    const header = (await page
      .getByTestId("entity-list-header")
      .boundingBox())!;
    const list = (await page
      .getByTestId("entity-list-scroller")
      .boundingBox())!;
    return { header: header.height, list: list.y - header.y };
  };
  const topic = await gap();
  await page.getByText("All Items", { exact: true }).first().click();
  await expect(sortButton(page)).toHaveCount(0);
  await expect.poll(gap).toEqual(topic);
});

for (const sidebar of [true, false]) {
  test(`the sort menu explains why relevance is unavailable with the Sidebar ${
    sidebar ? "shown" : "hidden"
  }`, async ({ page }, testInfo) => {
    await page.goto("/?scenario=startup-view-saved");
    await expect(page.getByTestId("saved-entity-list-scroller")).toBeVisible();
    await showSidebar(page, sidebar);
    await sortButton(page).click();
    await expect(choice(page, "timestamp")).toBeChecked();
    await expect(choice(page, "similarity")).toBeDisabled();
    await expect(choice(page, "similarity")).toHaveAccessibleDescription(/\S/);

    // The keyboard reaches the disabled choice but cannot choose it.
    await page.keyboard.press("ArrowUp");
    await expect(choice(page, "similarity")).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(choice(page, "timestamp")).toBeChecked();
    const image = testInfo.outputPath("topic-sort-unavailable.png");
    await page.screenshot({ path: image });
    await testInfo.attach("topic-sort-unavailable", {
      path: image,
      contentType: "image/png",
    });
  });
}
