import {
  waitForCaptureReady,
  control,
  test,
  expect,
  selectFilter,
} from "./fixtures";

async function openChoice(
  page: import("@playwright/test").Page,
  scenario: string
) {
  await page.goto(`/?scenario=${scenario}`);
  const dialog = page.getByRole("dialog");
  await expect(dialog).toBeVisible();
  await expect(dialog).toHaveAccessibleName(/\S/);
  await expect(dialog).toHaveAccessibleDescription(/\S/);
  // The choice is reachable before normal startup or the sidebar exists.
  await expect(page.locator("html")).not.toHaveAttribute(
    "data-capture-ready",
    "true"
  );
  return dialog;
}

for (const theme of ["light", "dark"] as const) {
  test(`automatic confirmation and reopened badge in ${theme}`, async ({
    page,
  }, testInfo) => {
    await page.emulateMedia({ colorScheme: theme });
    const dialog = await openChoice(page, `upgrade-older&theme=${theme}`);
    await expect(dialog).toHaveAttribute("data-library-version", "0.19");
    await expect(dialog).toHaveAttribute("data-target-version", "0.20");
    await testInfo.attach(`confirmation-${theme}`, {
      body: await page.screenshot({
        animations: "disabled",
        path: testInfo.outputPath(
          `upgrade-${theme}-${(await dialog.isVisible()) ? "confirmation" : "badge"}.png`
        ),
      }),
      contentType: "image/png",
    });
    await control(dialog, "button", "continue-read-only").click();
    await expect(dialog).not.toBeVisible();
    await waitForCaptureReady(page);
    const badge = control(page, "button", "library-options-trigger");
    await expect(badge).toHaveAccessibleName(/\S/);
    await expect(badge).toHaveAttribute("aria-haspopup", "dialog");
    await badge.focus();
    await expect(badge).toHaveAttribute("title", /\S/);
    // The first button of the toolbar group.
    const add = control(page, "button", "sidebar-add");
    const badgeBox = (await badge.boundingBox())!;
    const addBox = (await add.boundingBox())!;
    expect(badgeBox.x + badgeBox.width).toBeLessThanOrEqual(addBox.x);
    expect(
      Math.abs(badgeBox.y + badgeBox.height / 2 - addBox.y - addBox.height / 2)
    ).toBeLessThan(2);
    await testInfo.attach(`badge-${theme}`, {
      body: await page.screenshot({
        animations: "disabled",
        path: testInfo.outputPath(
          `upgrade-${theme}-${(await dialog.isVisible()) ? "confirmation" : "badge"}.png`
        ),
      }),
      contentType: "image/png",
    });
    // A normal sidebar rerender must not reopen the choice.
    await selectFilter(page, "unread");
    await expect(dialog).not.toBeVisible();
    await badge.click();
    await expect(dialog).toBeVisible();
    await control(dialog, "button", "continue-read-only").click();
    await expect(
      control(page.locator("[data-library-toolbar]"), "button", "refresh")
    ).toBeDisabled();
  });
}

test("failure retry and restart failure preserve read-only state", async ({
  page,
}) => {
  const dialog = await openChoice(page, "upgrade-failure");
  const confirmation = await dialog
    .locator("#library-upgrade-description")
    .textContent();
  await control(dialog, "button", "upgrade-library").click();
  await expect(dialog).toHaveAttribute("data-upgrade-state", "running");
  await expect(dialog.getByRole("status")).toBeVisible();
  await expect(control(dialog, "button", "upgrade-library")).toBeDisabled();
  await page.keyboard.press("Escape");
  await expect(dialog).toBeVisible();
  await expect(dialog).toHaveAttribute("data-upgrade-state", "failed");
  await expect(dialog.getByRole("alert")).toBeVisible();
  await control(dialog, "button", "retry-library-upgrade").click();
  await expect(dialog).toHaveAttribute("data-upgrade-state", "succeeded");
  await expect(dialog.getByRole("alert")).toBeVisible();
  await expect(dialog.locator("#library-upgrade-description")).not.toHaveText(
    confirmation!
  );
  await expect(dialog.getByRole("status")).toHaveText(/\S/);
  await expect(control(dialog, "button", "restart-xaga")).toBeEnabled();
  await control(dialog, "button", "restart-xaga").click();
  await expect(control(dialog, "button", "restart-xaga")).toBeEnabled();
  await control(dialog, "button", "continue-read-only").click();
  await expect(
    control(page.locator("[data-library-toolbar]"), "button", "refresh")
  ).toBeDisabled();
});

for (const scenario of ["resume", "resume-earlier"]) {
  test(`${scenario} offers explicit upgrade`, async ({ page }) => {
    const dialog = await openChoice(page, `upgrade-${scenario}`);
    await expect(dialog).toHaveAttribute(
      "data-read-only-cause",
      "pending_upgrade"
    );
    await expect(control(dialog, "button", "upgrade-library")).toBeEnabled();
    const gaps = await dialog
      .locator("#library-upgrade-description > p")
      .evaluateAll((paragraphs) => {
        const rootSize = parseFloat(
          getComputedStyle(document.documentElement).fontSize
        );
        return paragraphs
          .slice(1)
          .map(
            (paragraph, index) =>
              (paragraph.getBoundingClientRect().top -
                paragraphs[index].getBoundingClientRect().bottom) /
              rootSize
          );
      });
    expect(gaps).toHaveLength(2);
    expect(gaps[0]).toBeGreaterThan(0);
    expect(gaps[1]).toBeCloseTo(gaps[0]);
  });
}

for (const scenario of ["newer", "pending-other"]) {
  test(`${scenario} offers app update without conversion`, async ({ page }) => {
    const dialog = await openChoice(page, `upgrade-${scenario}`);
    await expect(control(dialog, "button", "upgrade-library")).toHaveCount(0);
    await control(dialog, "button", "upgrade-xaga").click();
    await expect(dialog.getByRole("alert")).toBeVisible();
    await expect(control(dialog, "button", "upgrade-xaga")).toBeEnabled();
  });
}

for (const [scenario, cause] of [["read-only", "lock_unavailable"]]) {
  test(`${scenario} explains without unsafe action`, async ({ page }) => {
    const dialog = await openChoice(page, scenario);
    await expect(dialog).toHaveAttribute("data-read-only-cause", cause);
    await expect(dialog.getByRole("button")).toHaveCount(1);
    await control(dialog, "button", "continue-read-only").click();
    await control(page, "button", "library-options-trigger").click();
    await expect(dialog).toBeVisible();
  });
}

test("progress survives a hidden sidebar", async ({ page }) => {
  const dialog = await openChoice(page, "upgrade-older");
  await control(dialog, "button", "upgrade-library").click();
  await page.setViewportSize({ width: 700, height: 900 });
  await expect(dialog).toHaveAttribute("data-upgrade-state", "succeeded");
  await expect(dialog.getByRole("alert")).toBeVisible();
});

test("transient polling failure retries observation and does not stop conversion", async ({
  page,
}) => {
  const dialog = await openChoice(page, "upgrade-poll-failure");
  await control(dialog, "button", "upgrade-library").click();
  await expect(dialog.getByRole("alert")).toBeVisible();
  await expect(dialog).toHaveAttribute("data-upgrade-state", "running");
  await expect(dialog).toHaveAttribute("data-upgrade-state", "succeeded");
  await expect(control(dialog, "button", "restart-xaga")).toBeEnabled();
});

for (const scenario of ["upgrade-model-delayed", "upgrade-model-unavailable"]) {
  test(`${scenario}: upgrading bypasses model initialization`, async ({
    page,
  }) => {
    const dialog = await openChoice(page, scenario);
    await control(dialog, "button", "upgrade-library").click();
    await expect(dialog).toHaveAttribute("data-upgrade-state", "succeeded");
    await expect(page.locator("html")).not.toHaveAttribute(
      "data-capture-ready",
      "true"
    );
  });
  test(`${scenario}: continuing read-only runs normal initialization`, async ({
    page,
  }) => {
    const dialog = await openChoice(page, scenario);
    await control(dialog, "button", "continue-read-only").click();
    await waitForCaptureReady(page);
    await expect(dialog).not.toBeVisible();
    await expect(
      control(page, "button", "library-options-trigger")
    ).toBeVisible();
  });
}

test("failed recovery hides unknown counts", async ({ page }) => {
  const dialog = await openChoice(page, "upgrade-read-failure");
  await control(dialog, "button", "upgrade-library").click();
  await expect(dialog).toHaveAttribute("data-upgrade-state", "failed");
  await expect(dialog.getByRole("alert")).toHaveCount(2);
  await control(dialog, "button", "continue-read-only").click();
  // Capture readiness requires counts; this fault intentionally withholds them.
  await expect(control(page, "button", "all-items")).toBeVisible();
  await expect(
    control(page, "button", "all-items").locator("..")
  ).not.toContainText(/\d/);
});

test("reopening checks status again after an external manifest change", async ({
  page,
}) => {
  const dialog = await openChoice(page, "upgrade-status-change");
  await expect(control(dialog, "button", "upgrade-library")).toBeVisible();
  const description = await dialog
    .locator("#library-upgrade-description")
    .textContent();
  await control(dialog, "button", "continue-read-only").click();
  await control(page, "button", "library-options-trigger").click();
  await expect(dialog).toHaveAttribute(
    "data-read-only-cause",
    "pending_other_version"
  );
  await expect(control(dialog, "button", "upgrade-library")).toHaveCount(0);
  await expect(control(dialog, "button", "upgrade-xaga")).toBeVisible();
  await expect(dialog.locator("#library-upgrade-description")).not.toHaveText(
    description!
  );
});

for (const scenario of [
  "upgrade-missing",
  "upgrade-layout",
  "upgrade-unversioned",
  "upgrade-unversioned-pending",
  "upgrade-invalid",
]) {
  test(`${scenario} offers only Quit and Switch Library, and blocks browsing`, async ({
    page,
  }) => {
    const dialog = await openChoice(page, scenario);
    await expect(dialog.getByRole("button")).toHaveCount(2);
    await expect(control(dialog, "button", "quit-xaga")).toBeEnabled();
    await expect(control(dialog, "button", "switch-library")).toBeEnabled();
    if (scenario === "upgrade-missing") {
      await expect(dialog).toContainText("The library was not found at");
    }
    if (scenario === "upgrade-unversioned-pending") {
      await expect(dialog).toContainText("its version is unknown");
    }
    await page.keyboard.press("Escape");
    await expect(dialog).toBeVisible();
    await expect(page.locator("html")).not.toHaveAttribute(
      "data-capture-ready",
      "true"
    );
  });
}

test("backup progress and failure leave upgrade choices available for retry", async ({
  page,
}) => {
  const dialog = await openChoice(page, "upgrade-backup-failure");
  const backup = dialog.getByRole("button", { name: "Backup and Upgrade" });
  await expect(dialog).toContainText("Index files are excluded");
  await backup.click();
  await expect(dialog.getByRole("status")).toContainText(
    "Backing up the library"
  );
  await expect(backup).toBeDisabled();
  await expect(dialog).toHaveAttribute("data-upgrade-state", "failed");
  await expect(dialog.getByRole("alert")).toContainText(
    "Could not back up the library"
  );
  await expect(control(dialog, "button", "continue-read-only")).toBeEnabled();
  await expect(
    control(dialog, "button", "retry-library-upgrade")
  ).toBeEnabled();
  await backup.click();
  await expect(dialog).toHaveAttribute("data-upgrade-state", "succeeded");
});

test("files left unconverted are listed until the user restarts", async ({
  page,
}) => {
  const dialog = await openChoice(page, "upgrade-skipped");
  await control(dialog, "button", "upgrade-library").click();
  const skipped = dialog.getByTestId("upgrade-skipped");
  await expect(skipped.getByRole("listitem")).toHaveText(["entries/garden.md"]);
  // The fixture cannot restart, so an attempt would show an error.
  await page.waitForTimeout(500);
  await expect(dialog.getByRole("alert")).toHaveCount(1);
  await control(dialog, "button", "restart-xaga").click();
  await expect(dialog.getByRole("alert")).toHaveCount(2);
  await expect(skipped).toBeVisible();
});
