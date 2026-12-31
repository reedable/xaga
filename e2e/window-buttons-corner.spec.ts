import type { Page } from "@playwright/test";
import {
  control,
  expect,
  setSidebarVisible,
  startCapture,
  test,
  waitForCaptureReady,
} from "./fixtures";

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
    test(`startup with an outdated list keeps the corner clear with the Sidebar ${place} at ${rootSize}px`, async ({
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
      await expect(restoredList(page)).toBeVisible();
      expect(await behindWindowButtons(page)).toEqual([]);
      await finishStartup(page);
      await expect(restoredList(page)).toHaveCount(0);
      await expect(page.getByTestId("entity-list-scroller")).toBeVisible();
      expect(await behindWindowButtons(page)).toEqual([]);
    });
  }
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
