import {
  articleButton,
  control,
  expect,
  expectSidebarSort,
  openArticle,
  reader,
  selectSidebarSort,
  shareAction,
  startCapture,
  test,
  waitForCaptureReady,
} from "./fixtures";

for (const theme of ["light", "dark"] as const) {
  test(`collection popup retains and clears filtering in ${theme} theme`, async ({
    page,
  }, testInfo) => {
    await startCapture(page, theme);
    const trigger = control(page, "button", "sidebar-sort-trigger");
    const filter = control(page, "textbox", "filter-collections");
    const shortcuts = control(page, "list", "sidebar-shortcuts-list");
    const topic = shortcuts.getByRole("button", {
      name: "Everyday discoveries",
      exact: true,
    });
    await expect(topic).toBeVisible();
    await expect(filter).not.toBeVisible();
    const unfilteredName = await trigger.getAttribute("aria-label");
    await trigger.focus();
    await page.keyboard.press("Enter");
    const popup = page.getByRole("dialog");
    await expect(popup).toHaveAccessibleName(/\S/);
    const sort = control(popup, "combobox", "sidebar-sort-select");
    await expect(sort).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(filter).toBeFocused();
    await filter.fill("no matching collection");
    await page.keyboard.press("Escape");
    await expect(trigger).toBeFocused();
    await expect(topic).not.toBeVisible();
    await expect(control(page, "button", "all-items")).toBeVisible();
    await expect(trigger).toHaveAccessibleName(/\S/);
    expect(await trigger.getAttribute("aria-label")).not.toBe(unfilteredName);
    await testInfo.attach("active-collection-filter", {
      body: await trigger.screenshot(),
      contentType: "image/png",
    });
    await trigger.click();
    await expect(filter).toHaveValue("no matching collection");
    await control(popup, "button", "clear-collection-filter").click();
    await expect(filter).toBeEmpty();
    await expect(filter).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(topic).toBeVisible();
    await expect(trigger).toHaveAttribute("aria-label", unfilteredName!);
    await trigger.click();
    await filter.fill("discoveries");
    // Clicking the backdrop dismisses without changing the filter.
    await page.mouse.click(1000, 700);
    await expect(popup).not.toBeVisible();
    await trigger.click();
    await expect(filter).toHaveValue("discoveries");
  });
}

test("collection popup remains usable in a short window and scales with root text size", async ({
  page,
}, testInfo) => {
  await page.setViewportSize({ width: 1440, height: 360 });
  await startCapture(page);
  const trigger = control(page, "button", "sidebar-sort-trigger");
  await trigger.click();
  const popup = page.getByRole("dialog");
  const initial = (await popup.boundingBox())!;
  await expect(
    control(popup, "combobox", "sidebar-sort-select")
  ).toBeInViewport();
  await expect(
    control(popup, "textbox", "filter-collections")
  ).toBeInViewport();
  await page.keyboard.press("Escape");
  await page.addStyleTag({ content: "html { font-size: 125%; }" });
  await trigger.click();
  const scaled = (await popup.boundingBox())!;
  expect(scaled.width).toBeGreaterThan(initial.width);
  expect(scaled.y).toBeGreaterThanOrEqual(0);
  expect(scaled.y + scaled.height).toBeLessThanOrEqual(
    page.viewportSize()!.height
  );
  await control(popup, "textbox", "filter-collections").fill("discoveries");
  await expect(control(popup, "textbox", "filter-collections")).toHaveValue(
    "discoveries"
  );
  await selectSidebarSort(page, "alphabetical");
  await expectSidebarSort(page, "alphabetical");
  await testInfo.attach("short-window-collection-popup", {
    body: await page.screenshot(),
    contentType: "image/png",
  });
});

test("unread collection filtering follows live counts and preserves the open Topic", async ({
  page,
}) => {
  await page.goto("/?fixture=shortcut-groups");
  await waitForCaptureReady(page);

  const trigger = control(page, "button", "sidebar-sort-trigger");
  const filter = control(page, "textbox", "filter-collections");
  const unread = control(page, "checkbox", "filter-collections-unread");
  const shortcuts = control(page, "list", "sidebar-shortcuts-list");
  const topicTitle = "Everyday discoveries";
  const topicShortcut = shortcuts.getByRole("button", {
    name: topicTitle,
    exact: true,
  });
  const emptyShortcut = shortcuts.getByRole("button", {
    name: "Collection 00",
    exact: true,
  });
  const unfilteredName = await trigger.getAttribute("aria-label");
  await expect(emptyShortcut).toBeVisible();
  await trigger.click();
  await expect(unread).not.toBeChecked();
  await expect(unread).toHaveAccessibleName(/\S/);
  await unread.focus();
  await page.keyboard.press("Space");
  await expect(unread).toBeChecked();
  await page.keyboard.press("Escape");
  await expect(trigger).toBeFocused();
  await expect(trigger).not.toHaveAttribute("aria-label", unfilteredName!);
  await expect(topicShortcut).toBeVisible();
  await expect(emptyShortcut).toHaveCount(0);
  await expect(
    shortcuts.locator('[data-shortcut-group="methods"]')
  ).toHaveCount(0);
  await expect(control(page, "button", "all-items")).toBeVisible();

  await trigger.click();
  await filter.fill("Research");
  await page.keyboard.press("Escape");
  await expect(topicShortcut).toBeVisible();
  await expect(emptyShortcut).toHaveCount(0);
  await trigger.click();
  await filter.fill("Collection 00");
  await page.keyboard.press("Escape");
  await expect(topicShortcut).toHaveCount(0);
  await expect(emptyShortcut).toHaveCount(0);
  await trigger.click();
  await control(page, "button", "clear-collection-filter").click();
  await expect(unread).toBeChecked();
  await page.keyboard.press("Escape");

  await control(page, "button", "sidebar-topics-toggle").click();
  const topics = control(page, "list", "sidebar-topics-list");
  const topic = topics.getByRole("button", { name: topicTitle, exact: true });
  await expect(
    topics.getByRole("button", { name: "Collection 00", exact: true })
  ).toHaveCount(0);
  await topic.click();
  const garden = "A garden for every season";
  await openArticle(page, garden);
  const articleUrl = page.url();
  await expect(topic).toHaveCount(0);
  await expect(articleButton(page, "Following the water")).toHaveCount(0);
  await expect(articleButton(page, garden)).toBeVisible();

  await shareAction(page, "toggle-read");
  await expect(topic).toHaveAttribute("aria-current", "true");
  await shareAction(page, "toggle-read");
  await expect(topic).toHaveCount(0);
  await expect(page).toHaveURL(articleUrl);
  await expect(reader(page).getByRole("heading", { level: 1 })).toHaveText(
    garden
  );
  await control(page, "button", "sidebar-shortcuts-toggle").click();
  await expect(
    shortcuts.locator('[data-shortcut-group="research"]')
  ).toHaveCount(0);

  await control(page, "button", "sidebar-sites-toggle").click();
  const sites = control(page, "list", "sidebar-sites-list");
  await expect(
    sites.getByRole("button", { name: "fieldnotes.example", exact: true })
  ).toBeVisible();
  await expect(
    sites.getByRole("button", { name: "workshop.example", exact: true })
  ).toHaveCount(0);
  await trigger.click();
  await unread.uncheck();
  await page.keyboard.press("Escape");
  await expect(
    sites.getByRole("button", { name: "workshop.example", exact: true })
  ).toBeVisible();
  await expect(trigger).toHaveAttribute("aria-label", unfilteredName!);
});

test("saved collection filtering hides collections without saved items and combines with unread", async ({
  page,
}, testInfo) => {
  await page.goto("/?fixture=shortcut-groups");
  await waitForCaptureReady(page);

  const trigger = control(page, "button", "sidebar-sort-trigger");
  const unread = control(page, "checkbox", "filter-collections-unread");
  const saved = control(page, "checkbox", "filter-collections-saved");
  const unfilteredName = await trigger.getAttribute("aria-label");
  await trigger.click();
  await expect(saved).not.toBeChecked();
  await expect(saved).toHaveAccessibleName(/\S/);
  await saved.focus();
  await page.keyboard.press("Space");
  await expect(saved).toBeChecked();
  await expect(unread).not.toBeChecked();
  await testInfo.attach("sidebar-filter-saved", {
    body: await page.getByRole("dialog").screenshot(),
    contentType: "image/png",
  });
  await page.keyboard.press("Escape");
  await expect(trigger).not.toHaveAttribute("aria-label", unfilteredName!);

  const shortcuts = control(page, "list", "sidebar-shortcuts-list");
  await expect(
    shortcuts.getByRole("button", { name: "Everyday discoveries", exact: true })
  ).toBeVisible();
  await expect(
    shortcuts.getByRole("button", { name: "Collection 00", exact: true })
  ).toHaveCount(0);
  await expect(
    shortcuts.locator('[data-shortcut-group="methods"]')
  ).toHaveCount(0);

  await control(page, "button", "sidebar-topics-toggle").click();
  const topics = control(page, "list", "sidebar-topics-list");
  await expect(
    topics.getByRole("button", { name: "Everyday discoveries", exact: true })
  ).toBeVisible();
  await expect(
    topics.getByRole("button", { name: "Collection 00", exact: true })
  ).toHaveCount(0);

  // Both Sites have saved articles, but only one has an unread article.
  await control(page, "button", "sidebar-sites-toggle").click();
  const sites = control(page, "list", "sidebar-sites-list");
  const workshop = sites.getByRole("button", {
    name: "workshop.example",
    exact: true,
  });
  await expect(workshop).toBeVisible();
  await trigger.click();
  await unread.check();
  await page.keyboard.press("Escape");
  await expect(workshop).toHaveCount(0);
  await expect(
    sites.getByRole("button", { name: "fieldnotes.example", exact: true })
  ).toBeVisible();

  await trigger.click();
  await unread.uncheck();
  await saved.uncheck();
  await page.keyboard.press("Escape");
  await expect(workshop).toBeVisible();
  await expect(trigger).toHaveAttribute("aria-label", unfilteredName!);
});
