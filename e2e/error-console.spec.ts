import { waitForCaptureReady, control, test, expect } from "./fixtures";

for (const theme of ["light", "dark"] as const) {
  test(`retains feed failures across console closure in ${theme}`, async ({
    page,
  }, testInfo) => {
    await page.goto(`/?scenario=refresh-many-failures&theme=${theme}`);
    await waitForCaptureReady(page);
    await control(page, "button", "refresh").first().click();
    const alert = page.getByRole("alert");
    await expect(alert).toBeVisible();
    await control(alert, "button", "open-error-console").click();
    const consoleWindow = page.getByRole("dialog");
    const groups = consoleWindow.locator("li[data-error-group]");
    await expect(groups).toHaveCount(14);
    await expect(consoleWindow.locator('[data-selected="true"]')).toHaveCount(
      0
    );
    await expect(groups.first().getByTestId("error-count")).toHaveText("1");
    const message = await groups.first().locator("h2").textContent();
    await groups.first().getByTestId("retained-error-details").click();
    const feedDialog = page.getByRole("dialog").last();
    await expect(feedDialog.locator("li[data-feed-id]")).toHaveCount(1);
    await control(feedDialog, "button", "close-feed-failures").click();
    await control(consoleWindow, "button", "close-error-console").click();
    await expect(consoleWindow).toHaveCount(0);
    // Opening history preserves the notification and its full-batch Details action.
    await control(alert, "button", "feed-refresh-details").click();
    await expect(
      page.getByRole("dialog").locator("li[data-feed-id]")
    ).toHaveCount(14);
    await control(
      page.getByRole("dialog"),
      "button",
      "close-feed-failures"
    ).click();
    await control(alert, "button", "open-error-console").click();
    await expect(consoleWindow.locator("li[data-error-group]")).toHaveCount(14);
    await expect(
      consoleWindow.locator("li[data-error-group]").first().locator("h2")
    ).toHaveText(message!);
    await testInfo.attach(`error-console-${theme}`, {
      body: await page.screenshot(),
      contentType: "image/png",
    });
  });
}

test("groups repeated unknown-target failures and clears history on session reset", async ({
  page,
}) => {
  await page.goto("/?scenario=refresh-refused");
  await waitForCaptureReady(page);
  const refresh = control(page, "button", "refresh").first();
  await refresh.click();
  const alert = page.getByRole("alert");
  await expect(alert).toBeVisible();
  await control(alert, "button", "dismiss-notification").click();
  await refresh.click();
  await expect(alert).toBeVisible();
  await control(alert, "button", "open-error-console").click();
  const consoleWindow = page.getByRole("dialog");
  await expect(consoleWindow.locator("li[data-error-group]")).toHaveCount(1);
  await expect(consoleWindow.getByTestId("error-count")).toHaveText("2");
  await expect(consoleWindow.locator('[data-selected="true"]')).toBeFocused();
  const times = consoleWindow.locator("time");
  expect(
    Date.parse((await times.nth(1).getAttribute("datetime"))!)
  ).toBeGreaterThanOrEqual(
    Date.parse((await times.nth(0).getAttribute("datetime"))!)
  );
  await page.goto("/?window=error-console");
  await waitForCaptureReady(page);
  await expect(page.locator("li[data-error-group]")).toHaveCount(0);
});
