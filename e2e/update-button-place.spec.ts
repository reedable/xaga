import type { Page } from "@playwright/test";
import {
  articleButton,
  control,
  expect,
  setSidebarVisible,
  startCapture,
  test,
  waitForCaptureReady,
} from "./fixtures";

const update = (page: Page) =>
  page.getByRole("button", { name: "Show latest articles" });
const restoredList = (page: Page) => page.getByTestId("restored-list-scroller");

/** Ends the check of the restored list, which the page must have shown first. */
async function finishStartup(page: Page) {
  await expect(restoredList(page)).toBeVisible();
  await page.evaluate(() =>
    window.dispatchEvent(new Event("capture:finish-startup"))
  );
}

async function setRootSize(page: Page, size: number) {
  await page.evaluate((value) => {
    document.documentElement.style.fontSize = `${value}px`;
  }, size);
}

/** Every control, icon and text in the window's top row that reaches into the space
 *  reserved for the window buttons. It names no control, so it also finds new ones. */
const behindWindowButtons = (page: Page) =>
  page.evaluate(() => {
    const lights = document
      .querySelector('[data-testid="traffic-light-spacer"]')!
      .getBoundingClientRect();
    const bottom =
      2 *
      parseFloat(
        getComputedStyle(document.documentElement).getPropertyValue(
          "--traffic-light-center"
        )
      );
    const reaches = (box: DOMRect) =>
      box.width > 1 &&
      box.height > 1 &&
      box.left < lights.right &&
      box.right > lights.left &&
      box.top < bottom &&
      box.bottom > lights.top;
    return [...document.body.querySelectorAll("*")]
      .filter((node) => {
        if (
          !node.checkVisibility({
            opacityProperty: true,
            visibilityProperty: true,
          })
        )
          return false;
        if (node.matches("button, a, input, svg, img, [role=button]"))
          return reaches(node.getBoundingClientRect());
        return [...node.childNodes].some((child) => {
          if (child.nodeType !== Node.TEXT_NODE || !child.textContent?.trim())
            return false;
          const range = document.createRange();
          range.selectNodeContents(child);
          return [...range.getClientRects()].some(reaches);
        });
      })
      .map((node) => node.getAttribute("aria-label") ?? node.textContent);
  });

for (const rootSize of [16, 24]) {
  for (const place of ["shown", "hidden", "read-only"]) {
    test(`Show Latest Articles is right above the articles with the Sidebar ${place} at ${rootSize}px`, async ({
      page,
    }) => {
      await page.goto(
        `/?scenario=startup-view-${place === "read-only" ? place : "scrolled"}`
      );
      if (place === "read-only")
        await control(page, "button", "continue-read-only").click();
      await waitForCaptureReady(page);
      if (place === "hidden") await setSidebarVisible(page, false);
      await setRootSize(page, rootSize);
      await finishStartup(page);
      await expect(update(page)).toBeVisible();
      await expect(update(page)).toHaveCount(1);
      await expect(update(page)).toHaveText("Show Latest Articles");
      expect(await behindWindowButtons(page)).toEqual([]);
      const button = (await update(page).boundingBox())!;
      const header = (await page
        .getByTestId("entity-list-header")
        .boundingBox())!;
      const list = (await restoredList(page).boundingBox())!;
      expect(button.y).toBeGreaterThanOrEqual(header.y + header.height);
      expect(button.y + button.height).toBeLessThanOrEqual(list.y);
      expect(button.x).toBeGreaterThanOrEqual(list.x);
      expect(button.x + button.width).toBeLessThanOrEqual(list.x + list.width);
    });
  }
}

test("an article that left the list fades out and the ones below take its place", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await page.goto("/?scenario=startup-view-scrolled-left");
  await finishStartup(page);
  await expect(update(page)).toBeVisible();
  const left = articleButton(page, "Viewport row 8");
  const next = articleButton(page, "Viewport row 9");
  const list = page.locator("#entity-list-column");
  const top = (await left.boundingBox())!.y;
  const buttonRow = await update(page).evaluate(
    (node) => node.parentElement!.getBoundingClientRect().height
  );
  // Records the height of the first row in every frame, until the live list appears.
  await list.evaluate((node) => {
    const heights: number[] = [];
    Object.assign(window, { rowHeights: heights });
    const row = node.querySelector(".MuiListItemButton-root")!;
    const record = () => {
      if (!row.isConnected) return;
      heights.push(row.getBoundingClientRect().height);
      requestAnimationFrame(record);
    };
    record();
  });
  await update(page).click();
  await expect(restoredList(page)).toHaveCount(0);
  await expect(left).toHaveCount(0);
  await expect
    .poll(async () =>
      Math.abs((await next.boundingBox())!.y - (top - buttonRow))
    )
    .toBeLessThanOrEqual(2);
  const heights = await page.evaluate(
    () => (window as unknown as { rowHeights: number[] }).rowHeights
  );
  // It passes through heights between its full one and none.
  expect(
    heights.filter((height) => height > 2 && height < heights[0] - 2).length
  ).toBeGreaterThan(3);
});

test("Show Latest Articles works from the keyboard", async ({ page }) => {
  await page.goto("/?scenario=startup-view-saved");
  await finishStartup(page);
  await expect(update(page)).toBeVisible();
  await update(page).focus();
  await page.keyboard.press("Enter");
  await expect(restoredList(page)).toHaveCount(0);
  await expect(page.getByTestId("entity-list-scroller")).toBeVisible();
  await expect(page.getByTestId("entity-list-header")).toBeFocused();
});

for (const visible of [true, false]) {
  test(`the ordinary window keeps the corner clear with the Sidebar ${visible ? "shown" : "hidden"}`, async ({
    page,
  }) => {
    await startCapture(page);
    await setSidebarVisible(page, visible);
    await expect.poll(() => behindWindowButtons(page)).toEqual([]);
  });
}
