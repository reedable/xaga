import { waitForCaptureReady, control, test, expect } from "./fixtures";

test("Settings exposes fetch controls, preserves exact values, and retains panel organization", async ({
  page,
}) => {
  await page.goto("/?window=settings");
  await waitForCaptureReady(page);
  await expect(control(page, "button", "switch-library")).toBeVisible();
  await expect(
    control(page, "switch", "inline-pdf-reader")
  ).toHaveAccessibleDescription(/\S/);
  await expect(
    control(page, "switch", "refresh-on-startup")
  ).toHaveAccessibleDescription(/\S/);
  const timeout = control(page, "textbox", "loaderTimeoutSecs");
  await expect(timeout).toHaveValue("10");
  await timeout.fill("9007199254740993");
  await timeout.press("Enter");
  await expect(timeout).toBeEnabled();
  await control(page, "button", "settings-security").click();
  const http = control(page, "switch", "httpAllowed");
  await expect(http).not.toBeChecked();
  await http.check();
  await expect(http).toBeChecked();
  await expect(
    control(page, "switch", "connectNonstandardPortsAllowed")
  ).not.toBeChecked();
  const redirects = control(page, "textbox", "maxRedirects");
  await expect(redirects).toHaveValue("3");
  await redirects.fill("11");
  await redirects.press("Enter");
  await expect(redirects).toHaveAttribute("aria-invalid", "true");
  await redirects.fill("0");
  await redirects.press("Enter");
  await expect(redirects).toHaveAttribute("aria-invalid", "false");
  await control(page, "button", "settings-privacy").click();
  await expect(page.getByTestId("website-sessions")).toBeVisible();
  await expect(control(page, "switch", "refererAllowed")).not.toBeChecked();
  await control(page, "switch", "gzipAllowed").check();
  await control(page, "button", "settings-general").click();
  await expect(timeout).toHaveValue("9007199254740993");
  await expect(control(page, "textbox", "feedMaxBodyBytes")).toHaveValue("10");
  const feedLimit = control(page, "textbox", "feedMaxBodyBytes");
  await feedLimit.fill("12.5");
  await feedLimit.press("Enter");
  await control(page, "button", "settings-security").click();
  await control(page, "button", "settings-general").click();
  await expect(feedLimit).toHaveValue("12.5");
  await control(page, "button", "settings-appearance").click();
  await expect(control(page, "heading", "reading-settings")).toBeVisible();
  await expect(control(page, "combobox", "article-view")).toBeVisible();
  await Promise.all([
    page.waitForEvent("load"),
    page.evaluate(() =>
      (
        window as Window & { xagaCapture?: { reset: () => void } }
      ).xagaCapture!.reset()
    ),
  ]);
  await waitForCaptureReady(page);
  await expect(timeout).toHaveValue("10");
});

test("Publisher JavaScript starts disabled and saves both choices", async ({
  page,
}) => {
  await page.goto("/?window=settings");
  await waitForCaptureReady(page);
  const privacy = control(page, "button", "settings-privacy");
  const general = control(page, "button", "settings-general");
  await privacy.click();

  const scripts = control(page, "switch", "publisherJavascriptAllowed");
  const images = control(page, "switch", "loadRemoteImage");
  await expect(scripts).toBeEnabled();
  await expect(scripts).toHaveAccessibleName(/\S/);
  await expect(scripts).toHaveAccessibleDescription(/\S/);
  await expect(scripts).not.toBeChecked();
  await scripts.check();
  await expect(scripts).toBeChecked();
  await expect(images).not.toBeChecked();

  await general.click();
  await privacy.click();
  await expect(scripts).toBeChecked();
  await scripts.uncheck();
  await expect(scripts).not.toBeChecked();
  await general.click();
  await privacy.click();
  await expect(scripts).toBeEnabled();
  await expect(scripts).not.toBeChecked();
});

test("main window persistence is an independent opt-in", async ({ page }) => {
  await page.goto("/?window=settings");
  await waitForCaptureReady(page);
  const privacy = control(page, "button", "settings-privacy");
  const general = control(page, "button", "settings-general");
  await privacy.click();

  const keepState = control(page, "switch", "persistMainWindowView");
  await expect(keepState).toBeEnabled();
  await expect(keepState).not.toBeChecked();
  await expect(keepState).toHaveAccessibleDescription(/quit and reopen/);
  await keepState.check();
  await general.click();
  await privacy.click();
  await expect(keepState).toBeChecked();
  await expect(control(page, "switch", "indexedDbAllowed")).not.toBeChecked();
  await keepState.uncheck();
  await general.click();
  await privacy.click();
  await expect(keepState).not.toBeChecked();
});

test("EasyPrivacy defaults to enabled and saves both choices", async ({
  page,
}) => {
  await page.goto("/?window=settings");
  const privacy = control(page, "button", "settings-privacy");
  const general = control(page, "button", "settings-general");
  await privacy.click();
  const easyPrivacy = control(page, "switch", "easyPrivacyEnabled");
  await expect(easyPrivacy).toBeEnabled();
  await expect(easyPrivacy).toBeChecked();
  await expect(easyPrivacy).toHaveAccessibleDescription(/\S/);

  await easyPrivacy.uncheck();
  await general.click();
  await privacy.click();
  await expect(easyPrivacy).toBeEnabled();
  await expect(easyPrivacy).not.toBeChecked();
  await easyPrivacy.check();
  await general.click();
  await privacy.click();
  await expect(easyPrivacy).toBeChecked();
});

test("EasyPrivacy refresh interval has a minimum and saves longer values", async ({
  page,
}) => {
  await page.goto("/?window=settings");
  const privacy = control(page, "button", "settings-privacy");
  const general = control(page, "button", "settings-general");
  await privacy.click();
  const interval = control(page, "textbox", "easyPrivacyRefreshDays");
  await expect(interval).toHaveValue("4");
  await interval.fill("3");
  await interval.press("Enter");
  await expect(interval).toHaveAttribute("aria-invalid", "true");
  await interval.fill("7");
  await interval.press("Enter");
  await expect(interval).toHaveAttribute("aria-invalid", "false");
  await expect(interval).toBeEnabled();
  await general.click();
  await privacy.click();
  await expect(interval).toHaveValue("7");
});

test("live image permission is independent of offline saving", async ({
  page,
}) => {
  await page.goto("/?window=settings");
  await waitForCaptureReady(page);
  const privacy = control(page, "button", "settings-privacy");
  const general = control(page, "button", "settings-general");
  await privacy.click();
  const live = control(page, "switch", "remoteImagesAllowed");
  const offline = control(page, "switch", "loadRemoteImage");

  await expect(live).toBeEnabled();
  await expect(live).toHaveAccessibleName(/\S/);
  await expect(live).toHaveAccessibleDescription(/\S/);
  await expect(live).not.toBeChecked();
  await offline.check();
  await live.check();
  await live.uncheck();

  await general.click();
  await privacy.click();
  await expect(live).toBeEnabled();
  await expect(live).not.toBeChecked();
  await expect(offline).toBeChecked();
});

test("Settings retains refused numeric edits for retry", async ({ page }) => {
  await page.goto("/?window=settings&scenario=settings-save-failure");
  await waitForCaptureReady(page);
  const timeout = control(page, "textbox", "feedTimeoutSecs");
  await expect(timeout).toHaveValue("10");
  await timeout.fill("35");
  await timeout.press("Enter");
  await expect(page.getByRole("alert")).toBeVisible();
  await expect(timeout).toHaveValue("35");
  await expect(timeout).toBeEnabled();
  await timeout.press("Enter");
  await expect(timeout).toBeEnabled();
  await control(page, "button", "settings-privacy").click();
  await control(page, "button", "settings-general").click();
  await expect(timeout).toHaveValue("35");
});

test("Settings place each control beside its label", async ({
  page,
}, testInfo) => {
  await page.emulateMedia({ colorScheme: "dark" });
  await page.setViewportSize({ width: 900, height: 1000 });
  await page.goto("/?window=settings&theme=dark");
  const field = control(page, "textbox", "feedMaxBodyBytes");
  await expect(field).toBeEnabled();
  await waitForCaptureReady(page);
  const fieldId = await field.getAttribute("id");
  const label = page.locator(`label[for="${fieldId}"]`);
  for (const name of ["inline-pdf-reader", "refresh-on-startup"]) {
    const fieldControl = control(page, "switch", name);
    const labelId = await fieldControl.getAttribute("aria-labelledby");
    const helpId = await fieldControl.getAttribute("aria-describedby");
    const labelBox = (await page.locator(`[id="${labelId}"]`).boundingBox())!;
    const helpBox = (await page.locator(`[id="${helpId}"]`).boundingBox())!;
    expect(Math.abs(labelBox.x - helpBox.x)).toBeLessThan(1);
  }
  const labelBounds = (await label.boundingBox())!;
  const fieldBounds = (await field.boundingBox())!;
  expect(labelBounds.x + labelBounds.width).toBeLessThanOrEqual(fieldBounds.x);
  expect(fieldBounds.y).toBeLessThan(labelBounds.y + labelBounds.height);
  expect(labelBounds.y).toBeLessThan(fieldBounds.y + fieldBounds.height);
  await page.screenshot({
    path: testInfo.outputPath("general-settings-dark.png"),
    fullPage: true,
  });
  await testInfo.attach("General settings", {
    path: testInfo.outputPath("general-settings-dark.png"),
    contentType: "image/png",
  });
});
