import {
  selectFilter,
  waitForCaptureReady,
  control,
  expect,
  test,
} from "./fixtures";
import type { Locator, Page } from "@playwright/test";

const away = (page: Page) => page.mouse.move(1000, 400);
const folderRow = (page: Page) =>
  page.locator('[data-group-heading="research"]');
const shortcutRow = (page: Page) =>
  page
    .getByTestId("shortcut-actions")
    .locator("xpath=ancestor::div[1]")
    .and(page.locator(":not([data-group-heading])"))
    .first();

async function start(page: Page) {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/?scenario=sidebar-sticky");
  await waitForCaptureReady(page);
  // Collections show a count only under Unread or Saved.
  await selectFilter(page, "unread");
  await expect(folderRow(page)).toBeVisible();
}

function parts(row: Locator) {
  // Hidden-inclusive: an open menu marks the rest of the page inert for assistive technology.
  const actions = control(row, "button", "shortcut-actions", true);
  return {
    actions,
    // The row's CSS fades this wrapper, not the button itself.
    shown: actions.locator("xpath=../.."),
    count: row.locator("[data-collection-count]").locator(".."),
    primary: row
      .locator(
        'a, [role="button"], button:not([data-testid="shortcut-actions"])'
      )
      .first(),
  };
}

for (const [kind, rowOf] of [
  ["folder", folderRow],
  ["shortcut", shortcutRow],
] as const) {
  test(`${kind} actions replace the unread count only on hover, button focus, or an open menu`, async ({
    page,
  }) => {
    await start(page);
    const row = rowOf(page);
    // Measure where the row stays: hovering scrolls an off-screen row into view.
    await row.scrollIntoViewIfNeeded();
    await expect(row).toBeVisible();
    const { actions, shown, count, primary } = parts(row);
    await expect(count).toBeVisible();
    const space = await count.boundingBox();
    const text = await count.textContent();

    await away(page);
    await expect(shown).toHaveCSS("opacity", "0");
    await expect(count).toHaveCSS("opacity", "1");

    await row.hover();
    await expect(shown).toHaveCSS("opacity", "1");
    await expect(count).toHaveCSS("opacity", "0");
    expect(await count.boundingBox()).toEqual(space);
    expect(await count.textContent()).toBe(text);

    // Focus on another control in the row keeps the count visible.
    await away(page);
    await primary.focus();
    await expect(primary).toBeFocused();
    await expect(shown).toHaveCSS("opacity", "0");
    await expect(count).toHaveCSS("opacity", "1");

    await page.keyboard.press("Tab");
    await expect(actions).toBeFocused();
    await expect(shown).toHaveCSS("opacity", "1");
    await expect(count).toHaveCSS("opacity", "0");

    await page.keyboard.press("Enter");
    await expect(page.getByRole("menu")).toBeVisible();
    await away(page);
    await expect(shown).toHaveCSS("opacity", "1");
    await expect(count).toHaveCSS("opacity", "0");

    await page.keyboard.press("Escape");
    await expect(page.getByRole("menu")).toHaveCount(0);
    await actions.blur();
    await expect(shown).toHaveCSS("opacity", "0");
    await expect(count).toHaveCSS("opacity", "1");
  });
}

test("tag actions replace the count as shortcut actions do", async ({
  page,
}, testInfo) => {
  await start(page);
  await control(page, "button", "sidebar-tags-toggle").click();
  const tag = control(page, "button", "tag-row", true).first();
  const row = tag.locator(
    'xpath=ancestor::div[contains(@class,"TagActionRow")]'
  );
  const actions = row.locator("[data-tag-action]");
  const count = row.locator("[data-collection-count]").locator("..");
  const feedEdge = async () => {
    const box = (await row.locator("[data-collection-count]").boundingBox())!;
    return box.x + box.width;
  };
  await away(page);
  await expect(actions).toHaveCSS("opacity", "0");
  await expect(count).toHaveCSS("opacity", "1");
  // The count ends where every other collection's count ends.
  const allItems = (await control(page, "button", "all-items")
    .locator("xpath=..")
    .locator("[data-collection-count]")
    .boundingBox())!;
  expect(await feedEdge()).toBeCloseTo(allItems.x + allItems.width, 0);

  await row.hover();
  await testInfo.attach("tag-actions-hover", {
    body: await page.locator("#sidebar-column").screenshot({
      path: testInfo.outputPath("tag-actions-hover.png"),
    }),
    contentType: "image/png",
  });
  await expect(actions).toHaveCSS("opacity", "1");
  await expect(count).toHaveCSS("opacity", "0");

  // A selected, focused tag keeps its count.
  await tag.click();
  await away(page);
  await expect(actions).toHaveCSS("opacity", "0");
  await expect(count).toHaveCSS("opacity", "1");

  await page.keyboard.press("Tab");
  await expect(actions).toBeFocused();
  await expect(actions).toHaveCSS("opacity", "1");
  await expect(count).toHaveCSS("opacity", "0");

  await page.keyboard.press("Enter");
  await expect(page.getByRole("menu")).toBeVisible();
  await away(page);
  await expect(count).toHaveCSS("opacity", "0");
  await expect(actions).toHaveCSS("opacity", "1");
});
