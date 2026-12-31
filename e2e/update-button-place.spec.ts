import type { Page } from "@playwright/test";
import {
  control,
  expect,
  setSidebarVisible,
  startCapture,
  test,
  waitForCaptureReady,
} from "./fixtures";

const update = (page: Page) =>
  page.getByRole("button", { name: "Show updated list" });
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
  test(`Update is at the bottom of the Sidebar, clear of the window buttons, at ${rootSize}px`, async ({
    page,
  }) => {
    await page.goto("/?scenario=startup-view-scrolled");
    await setRootSize(page, rootSize);
    await finishStartup(page);
    await expect(update(page)).toBeVisible();
    await expect(update(page)).toHaveCount(1);
    await expect(update(page)).toHaveText("Show Updated List");
    expect(await behindWindowButtons(page)).toEqual([]);
    const button = (await update(page).boundingBox())!;
    const lists = (await page.getByTestId("sidebar-lists").boundingBox())!;
    const sidebar = (await page.locator("#sidebar-column").boundingBox())!;
    expect(button.y).toBeGreaterThanOrEqual(lists.y + lists.height - 1);
    expect(button.y + button.height).toBeLessThanOrEqual(
      sidebar.y + sidebar.height
    );
    expect(button.x).toBeGreaterThanOrEqual(sidebar.x);
    expect(button.x + button.width).toBeLessThanOrEqual(
      sidebar.x + sidebar.width
    );
  });
}

test("Update stays in view at the minimum window height", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 256 });
  await page.goto("/?scenario=startup-view-scrolled");
  await finishStartup(page);
  await expect(update(page)).toBeInViewport({ ratio: 1 });
  // A click fails if anything in the Sidebar shows over it.
  await update(page).click();
  await expect(restoredList(page)).toHaveCount(0);
  expect(await behindWindowButtons(page)).toEqual([]);
});

test("the lists take the space back after Update", async ({ page }) => {
  await page.goto("/?scenario=startup-view-scrolled");
  await finishStartup(page);
  const lists = page.getByTestId("sidebar-lists");
  await expect(update(page)).toBeVisible();
  const before = (await lists.boundingBox())!.height;
  await update(page).click();
  await expect(update(page)).toHaveCount(0);
  await expect(restoredList(page)).toHaveCount(0);
  await expect
    .poll(async () => (await lists.boundingBox())!.height)
    .toBeGreaterThan(before);
});

test("Update works from the keyboard", async ({ page }) => {
  await page.goto("/?scenario=startup-view-saved");
  await finishStartup(page);
  await expect(update(page)).toBeVisible();
  await update(page).focus();
  await page.keyboard.press("Enter");
  await expect(restoredList(page)).toHaveCount(0);
  await expect(page.getByTestId("entity-list-scroller")).toBeVisible();
  await expect(page.getByTestId("entity-list-header")).toBeFocused();
});

for (const place of ["with the Sidebar hidden", "in a read-only library"]) {
  test(`Update stays above the list ${place}`, async ({ page }) => {
    if (place === "in a read-only library") {
      await page.goto("/?scenario=startup-view-read-only");
      await control(page, "button", "continue-read-only").click();
    } else {
      await page.goto("/?scenario=startup-view-saved");
      await waitForCaptureReady(page);
      await setSidebarVisible(page, false);
    }
    await finishStartup(page);
    await expect(update(page)).toHaveCount(1);
    await expect(update(page)).toHaveText("Show Updated List");
    await expect(
      page.locator("#entity-list-column").getByRole("button", {
        name: "Show updated list",
      })
    ).toBeVisible();
    expect(await behindWindowButtons(page)).toEqual([]);
  });
}

for (const visible of [true, false]) {
  test(`the ordinary window keeps the corner clear with the Sidebar ${visible ? "shown" : "hidden"}`, async ({
    page,
  }) => {
    await startCapture(page);
    await setSidebarVisible(page, visible);
    await expect.poll(() => behindWindowButtons(page)).toEqual([]);
  });
}
