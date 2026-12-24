import {
  addFromSidebar,
  control,
  expect,
  setSidebarVisible,
  startCapture,
  test,
  libraryFilter,
} from "./fixtures";

test("the Sidebar toggle hides and shows the Sidebar from either button group", async ({
  page,
}) => {
  await startCapture(page);
  const toggle = control(page, "button", "sidebar-toggle");
  const resize = page.getByTestId("sidebar-column-resize");
  await expect(toggle).toHaveCount(1);
  await expect(toggle).toHaveAccessibleName("Sidebar…");
  await expect(toggle).toHaveAttribute("title", "Sidebar…");
  await expect(toggle).toHaveAttribute("aria-pressed", "true");

  // The Sidebar fills the height of the row, as the other columns do.
  const columnHeight = (await page.locator("#sidebar-column").boundingBox())!
    .height;
  const listHeight = (await page.locator("#entity-list-column").boundingBox())!
    .height;
  expect(columnHeight).toBeCloseTo(listHeight, 0);

  // In the Sidebar's group it follows Refresh.
  const refresh = control(page, "button", "refresh").first();
  const refreshBox = (await refresh.boundingBox())!;
  const toggleBox = (await toggle.boundingBox())!;
  expect(toggleBox.x).toBeGreaterThanOrEqual(refreshBox.x + refreshBox.width);

  await toggle.click();
  await expect(resize).toHaveCount(0);
  await expect(toggle).toHaveCount(1);
  await expect(toggle).toHaveAttribute("aria-pressed", "false");
  await expect(libraryFilter(page)).toHaveCount(0);

  // In the List View's group it follows New and Refresh, and Filter is absent.
  const listRefresh = control(page, "button", "refresh-collection");
  const listRefreshBox = (await listRefresh.boundingBox())!;
  const listToggleBox = (await toggle.boundingBox())!;
  expect(listToggleBox.x).toBeGreaterThanOrEqual(
    listRefreshBox.x + listRefreshBox.width
  );
  const addBox = (await control(page, "button", "sidebar-add").boundingBox())!;
  expect(addBox.x + addBox.width).toBeLessThanOrEqual(listRefreshBox.x + 0.5);

  await toggle.click();
  await expect(resize).toHaveCount(1);
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
});

test("the Sidebar toggle works from the keyboard and follows the menu item", async ({
  page,
}) => {
  await startCapture(page);
  const toggle = control(page, "button", "sidebar-toggle");
  const resize = page.getByTestId("sidebar-column-resize");

  await toggle.focus();
  await page.keyboard.press("Enter");
  await expect(resize).toHaveCount(0);
  await expect(toggle).toBeFocused();
  await expect(toggle).toHaveAttribute("aria-pressed", "false");

  await setSidebarVisible(page, true);
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await setSidebarVisible(page, false);
  await expect(toggle).toHaveAttribute("aria-pressed", "false");
});

test("New offers everything the Sidebar can add while the Sidebar stays hidden", async ({
  page,
}) => {
  await startCapture(page);
  await setSidebarVisible(page, false);
  const add = control(page, "button", "sidebar-add");
  await expect(add).toHaveCount(1);
  const dialog = page.getByRole("dialog");
  for (const item of [
    "add-feed",
    "add-topic",
    "create-folder",
    "create-smart-folder",
  ] as const) {
    await addFromSidebar(page, item);
    await expect(dialog).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
  }

  await addFromSidebar(page, "create-folder");
  await control(dialog, "textbox", "group-title").fill("Reading plan");
  await control(dialog, "button", "save").click();
  await expect(dialog).toHaveCount(0);
  await expect(page.locator("#sidebar-column")).toHaveCount(0);

  await setSidebarVisible(page, true);
  await expect(
    page.getByRole("button", { name: "Reading plan" }).first()
  ).toBeVisible();
});

test("the hidden-Sidebar header keeps the collection Edit button in its own group", async ({
  page,
}) => {
  await startCapture(page);
  await control(page, "button", "sidebar-toggle").click();
  await page.getByRole("combobox", { name: /Browse collections/ }).click();
  await page
    .getByRole("option", { name: "Everyday discoveries" })
    .first()
    .click();
  const edit = control(page, "button", "edit-collection");
  const toggle = control(page, "button", "sidebar-toggle");
  await expect(edit).toBeVisible();
  const editBox = (await edit.boundingBox())!;
  const toggleBox = (await toggle.boundingBox())!;
  expect(editBox.x).toBeGreaterThan(toggleBox.x + toggleBox.width);
});

test("the Sidebar slides its width when motion is allowed, and the List View header changes at once", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await startCapture(page);
  const column = page.locator("#sidebar-column");
  // The frame around the column is what animates; the column keeps its width.
  const frame = page.locator(".MuiCollapse-root:has(#sidebar-column)");
  const frameWidth = async () => (await frame.boundingBox())?.width ?? 0;
  const full = await frameWidth();
  const listColumn = page.locator("#entity-list-column");
  const listWidth = (await listColumn.boundingBox())!.width;
  await control(page, "button", "sidebar-toggle").click();

  // The header already offers the List View's own group, while the Sidebar
  // is still on its way out and cannot take focus.
  await expect(control(page, "button", "refresh-collection")).toBeVisible();
  await expect(column).toHaveAttribute("inert", "");
  await expect.poll(frameWidth).toBeLessThan(full);
  expect(await frameWidth()).toBeGreaterThan(0);

  // Each column keeps its own width throughout; the Sidebar's does not
  // change theirs.
  expect((await listColumn.boundingBox())!.width).toBeCloseTo(listWidth, 0);

  await expect(column).toHaveCount(0);
  await expect(page.getByTestId("sidebar-column-resize")).toHaveCount(0);

  await control(page, "button", "sidebar-toggle").click();
  await expect.poll(frameWidth).toBeGreaterThan(0);
  await expect.poll(frameWidth).toBeCloseTo(full, 0);
  await expect(column).not.toHaveAttribute("inert", "");
});

test("the library's buttons open and close with the Sidebar while the Edit button stays put", async ({
  page,
}, testInfo) => {
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await startCapture(page);
  await control(page, "button", "sidebar-topics-toggle").click();
  await control(page, "list", "sidebar-topics-list")
    .getByRole("button", { name: "Everyday discoveries", exact: true })
    .click();
  await expect(control(page, "button", "edit-collection")).toBeVisible();

  /** Press the toggle and record each frame until the transition is over. */
  const press = (name: string) =>
    test.step(name, async () => {
      const frames = page.evaluate(async () => {
        const column = document.querySelector("#entity-list-column")!;
        const find = (id: string) =>
          column.querySelector<HTMLElement>(`[data-testid="${id}"]`);
        const frames: { opened: number; opacity: number; edit: number }[] = [];
        const start = performance.now();
        while (performance.now() - start < 700) {
          await new Promise(requestAnimationFrame);
          const right = column.getBoundingClientRect().right;
          const group =
            find("refresh-collection")?.closest<HTMLElement>(
              ".MuiCollapse-root"
            );
          const faded = group?.querySelector<HTMLElement>(
            ".MuiCollapse-wrapperInner > *"
          );
          frames.push({
            opened: group?.getBoundingClientRect().width ?? 0,
            opacity: faded ? Number(getComputedStyle(faded).opacity) : 0,
            edit:
              right - find("edit-collection")!.getBoundingClientRect().right,
          });
        }
        return frames;
      });
      await page
        .locator("[data-testid='sidebar-toggle']")
        .and(page.locator(":not([inert] *)"))
        .click();
      return frames;
    });

  for (const opening of [true, false]) {
    const frames = await press(opening ? "hide" : "show");
    const widest = Math.max(...frames.map(({ opened }) => opened));
    // Some frame is partly open and partly faded: the buttons did not jump.
    expect(
      frames.some(
        ({ opened, opacity }) =>
          opened > 1 && opened < widest - 1 && opacity > 0 && opacity < 1
      )
    ).toBe(true);
    const last = frames[frames.length - 1];
    expect(last.opened).toBeCloseTo(opening ? widest : 0, 0);
    expect(last.opacity).toBe(opening ? 1 : 0);
    // The Edit button keeps its place at the end of the header throughout.
    for (const { edit } of frames) expect(edit).toBeCloseTo(frames[0].edit, 0);
  }

  // Frames of the transition, for a person to look at.
  const toggle = control(page, "button", "sidebar-toggle");
  await toggle.click();
  for (const time of [60, 120, 180, 240, 300]) {
    await page.evaluate((time) => {
      for (const animation of document.getAnimations()) {
        animation.pause();
        animation.currentTime = time;
      }
    }, time);
    const image = testInfo.outputPath(`library-buttons-${time}.png`);
    await page.screenshot({
      path: image,
      clip: { x: 0, y: 0, width: 640, height: 120 },
    });
    await testInfo.attach(`library-buttons-${time}`, {
      path: image,
      contentType: "image/png",
    });
  }
});

test("the List View header changes height gradually when the Sidebar is hidden", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await startCapture(page);
  await page.evaluate(() => {
    const target = window as unknown as { heights: number[]; done: boolean };
    target.heights = [];
    target.done = false;
    const header = document.querySelector(
      '[data-testid="entity-list-header"]'
    )!;
    const start = performance.now();
    const sample = () => {
      target.heights.push(header.getBoundingClientRect().height);
      if (performance.now() - start < 800) requestAnimationFrame(sample);
      else target.done = true;
    };
    sample();
  });
  await control(page, "button", "sidebar-toggle").click();
  await expect
    .poll(() =>
      page.evaluate(() => (window as unknown as { done: boolean }).done)
    )
    .toBe(true);
  const heights = await page.evaluate(
    () => (window as unknown as { heights: number[] }).heights
  );
  const first = heights[0];
  const last = heights[heights.length - 1];
  expect(last).toBeGreaterThan(first);
  // Some frame lies strictly between the two heights: it did not jump.
  expect(heights.some((h) => h > first + 1 && h < last - 1)).toBe(true);
});
