import type { Page } from "@playwright/test";
import {
  control,
  expect,
  setSidebarVisible,
  test,
  waitForCaptureReady,
} from "./fixtures";

// The Sidebar and List View Refresh buttons start the same refresh. Only one is
// on screen at a time, so a refresh begun from one must show on the other when
// the Sidebar is shown or hidden, and the other must not start a second one.
const sidebarRefresh = (page: Page) =>
  control(page, "button", "refresh").first();
const busy = async (button: ReturnType<typeof control>) => {
  await expect(button).toBeDisabled();
  // The icon turns, not the button.
  await expect(button.locator("svg")).toHaveCSS("animation-name", /turn/);
};

// The suite reduces motion.
test.beforeEach(({ page }) =>
  page.emulateMedia({ reducedMotion: "no-preference" })
);

test("a refresh started in the Sidebar shows on the List View button", async ({
  page,
}) => {
  await page.goto("/?scenario=refresh-slow");
  await waitForCaptureReady(page);
  await sidebarRefresh(page).click();
  await busy(sidebarRefresh(page));
  await setSidebarVisible(page, false);
  await busy(control(page, "button", "refresh-collection"));
  await expect(control(page, "button", "refresh-collection")).toBeEnabled({
    timeout: 8000,
  });
});

test("a refresh started in the List View shows on the Sidebar button", async ({
  page,
}) => {
  await page.goto("/?scenario=refresh-slow");
  await waitForCaptureReady(page);
  await setSidebarVisible(page, false);
  await control(page, "button", "refresh-collection").click();
  await busy(control(page, "button", "refresh-collection"));
  await setSidebarVisible(page, true);
  await busy(sidebarRefresh(page));
  await expect(sidebarRefresh(page)).toBeEnabled({
    timeout: 8000,
  });
});

test("a refresh shows without motion when motion is reduced", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/?scenario=refresh-slow");
  await waitForCaptureReady(page);
  const refresh = sidebarRefresh(page);
  const icon = refresh.locator("svg");
  const color = () => icon.evaluate((node) => getComputedStyle(node).color);
  await refresh.click();
  await expect(refresh).toBeDisabled();
  await expect(icon).toHaveCSS("animation-name", "none");
  const refreshing = await color();
  await expect(refresh).toBeEnabled({ timeout: 8000 });
  await expect.poll(color).not.toBe(refreshing);
});
