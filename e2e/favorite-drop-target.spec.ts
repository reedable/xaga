import type { Locator, Page } from "@playwright/test";
import { control, expect, test, waitForCaptureReady } from "./fixtures";

const heading = (page: Page, id: string) =>
  page.locator(`[data-group-heading="${id}"]`);

const sectionHeader = (page: Page) =>
  page.locator('[data-sidebar-section-header="favorites"]');

/** The area drawn as the drop target: a folder's ID, "root", or null. */
const dropTarget = (page: Page) =>
  page.evaluate(() => {
    const list = document.querySelector(
      '[data-testid="sidebar-favorites-list"]'
    )!;
    const header = document.querySelector(
      '[data-sidebar-section-header="favorites"]'
    )!;
    const marked = [header, ...list.querySelectorAll("div")].filter(
      (element) =>
        getComputedStyle(element, "::after").content === '""' &&
        // Compact mode keeps an invisible header for measurement.
        getComputedStyle(element).visibility === "visible"
    );
    if (marked.length > 1) throw new Error("More than one drop target");
    return marked[0]
      ? (marked[0].getAttribute("data-favorite-group") ?? "root")
      : null;
  });

async function moveOver(page: Page, target: Locator) {
  const box = (await target.boundingBox())!;
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y, { steps: 4 });
  // The step that enters an element sends no dragover. A real drag repeats it.
  await page.mouse.move(x + 1, y);
}

for (const theme of ["light", "dark"] as const)
  test(`dragging marks the area that receives the drop in ${theme}`, async ({
    page,
  }, testInfo) => {
    await page.goto(`/?scenario=favorite-destination&theme=${theme}`);
    await waitForCaptureReady(page);
    const row = control(page, "list", "sidebar-favorites-list")
      .getByRole("listitem")
      .first();
    expect(await dropTarget(page)).toBeNull();

    await row.hover();
    await page.mouse.down();
    await moveOver(page, heading(page, "work"));
    await expect.poll(() => dropTarget(page)).toBe("work");
    await testInfo.attach("folder", {
      body: await page.screenshot({
        path: testInfo.outputPath("folder.png"),
        clip: { x: 0, y: 0, width: 360, height: 700 },
      }),
      contentType: "image/png",
    });
    // The innermost folder receives the drop.
    await moveOver(page, heading(page, "notes-one"));
    await expect.poll(() => dropTarget(page)).toBe("notes-one");
    await moveOver(page, sectionHeader(page));
    await expect.poll(() => dropTarget(page)).toBe("root");
    await page.screenshot({
      path: testInfo.outputPath("root.png"),
      clip: { x: 0, y: 0, width: 360, height: 700 },
    });
    // Nothing is marked outside the list, or once the drag ends.
    await page.mouse.move(900, 500, { steps: 4 });
    await expect.poll(() => dropTarget(page)).toBeNull();
    await moveOver(page, heading(page, "personal"));
    await expect.poll(() => dropTarget(page)).toBe("personal");
    await page.mouse.up();
    await expect.poll(() => dropTarget(page)).toBeNull();
    await expect(
      page.locator('[data-favorite-group="personal"]').getByRole("listitem")
    ).toHaveCount(1);
  });

test("a folder is not a drop target for itself or its contents", async ({
  page,
}) => {
  await page.goto("/?scenario=favorite-destination");
  await waitForCaptureReady(page);
  await heading(page, "work").hover();
  await page.mouse.down();
  await moveOver(page, heading(page, "personal"));
  await expect.poll(() => dropTarget(page)).toBe("personal");
  await moveOver(page, heading(page, "notes-one"));
  await expect.poll(() => dropTarget(page)).toBeNull();
  await moveOver(page, heading(page, "work"));
  await expect.poll(() => dropTarget(page)).toBeNull();
  await page.mouse.up();
});

for (const { layout, height } of [
  { layout: "tall", height: 900 },
  { layout: "compact", height: 480 },
])
  test(`the top level stays within reach while dragging out of a long list in the ${layout} layout`, async ({
    page,
  }, testInfo) => {
    await page.setViewportSize({ width: 1440, height });
    await page.goto("/?scenario=sidebar-sticky");
    await waitForCaptureReady(page);
    const row = control(page, "list", "sidebar-favorites-list").getByRole(
      "button",
      { name: "Collection 00", exact: true }
    );
    const folder = row.locator("xpath=ancestor::*[@data-favorite-group][1]");
    await expect(folder).toHaveCount(1);
    // With only folders at the top level, no row there can take the drop.
    const topLevel = page.locator(
      '[data-testid="sidebar-favorites-list"] [draggable="true"]:not([draggable="true"] [draggable="true"])'
    );
    expect(
      await topLevel.evaluateAll((nodes) =>
        nodes.every((node) => node.hasAttribute("data-favorite-group"))
      )
    ).toBe(true);
    expect(await topLevel.count()).toBeGreaterThan(0);
    await row.scrollIntoViewIfNeeded();
    await row.hover();
    await page.mouse.down();
    await moveOver(page, heading(page, "sources"));
    const label = page.getByText("Move to top level of Favorites");
    // Compact mode has no section headers.
    const box = layout === "compact" ? label : sectionHeader(page);
    await expect(label).toHaveCount(layout === "compact" ? 1 : 0);
    await expect(box).toBeInViewport({ ratio: 1 });
    await moveOver(page, box);
    await expect.poll(() => dropTarget(page)).toBe("root");
    await page.screenshot({
      path: testInfo.outputPath(`long-${layout}.png`),
      clip: { x: 0, y: 0, width: 360, height },
    });
    await page.mouse.up();
    await expect(folder).toHaveCount(0);
    await expect(row).toHaveCount(1);
  });
