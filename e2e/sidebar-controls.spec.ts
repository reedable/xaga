import {
  articleButton,
  control,
  expect,
  expectFilter,
  openFilterPanel,
  setSidebarVisible,
  openArticle,
  reader,
  selectFilter,
  shareAction,
  startCapture,
  test,
  waitForCaptureReady,
  closeFilterPanel,
  libraryFilter,
} from "./fixtures";

for (const theme of ["light", "dark"] as const) {
  test(`filter panel retains and clears filtering in ${theme} theme`, async ({
    page,
  }, testInfo) => {
    await startCapture(page, theme);
    const trigger = control(page, "button", "sidebar-filter-trigger");
    const filter = libraryFilter(page);
    const topic = control(page, "list", "sidebar-shortcuts-list").getByRole(
      "button",
      { name: "Everyday discoveries", exact: true }
    );
    await expect(topic).toBeVisible();
    await expect(filter).toHaveCount(0);
    await expect(trigger).toHaveAttribute("aria-expanded", "false");
    const unfilteredName = await trigger.getAttribute("aria-label");
    await trigger.focus();
    await page.keyboard.press("Enter");
    await expect(filter).toBeFocused();
    await expect(filter).toHaveAccessibleName(/\S/);
    await expect(trigger).toHaveAttribute("aria-expanded", "true");
    const group = page.getByRole("radiogroup");
    await expect(group).toHaveAccessibleName(/\S/);
    await expect(group.getByRole("radio")).toHaveCount(3);
    for (const option of await group.getByRole("radio").all())
      await expect(option).toHaveAccessibleName(/\S/);
    await page.keyboard.press("Shift+Tab");
    await expect(control(page, "radio", "filter-all")).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(filter).toBeFocused();
    await filter.fill("no matching collection");
    await closeFilterPanel(page);
    await expect(trigger).toBeFocused();
    await expect(filter).toHaveCount(0);
    await expect(topic).toHaveCount(0);
    await expect(control(page, "button", "all-items")).toBeVisible();
    expect(await trigger.getAttribute("aria-label")).not.toBe(unfilteredName);
    await trigger.click();
    await expect(filter).toHaveValue("no matching collection");
    await libraryFilter(page).fill("");
    await expect(filter).toBeEmpty();
    await expect(filter).toBeFocused();
    await expect(topic).toBeVisible();
    await expect(trigger).toHaveAttribute("aria-label", unfilteredName!);
    // Choosing a collection leaves the panel open.
    await filter.fill("discoveries");
    await topic.click();
    await expect(filter).toHaveValue("discoveries");
    await testInfo.attach("filter-panel", {
      body: await page.screenshot(),
      contentType: "image/png",
    });
    // Hiding and showing the Sidebar keeps the panel.
    await setSidebarVisible(page, false);
    await expect(filter).toHaveCount(0);
    await setSidebarVisible(page, true);
    await expect(filter).toHaveValue("discoveries");
    await expect(filter).not.toBeFocused();
    await trigger.click();
    await expect(filter).toHaveCount(0);
  });
}

test("headers count matches and names highlight them", async ({
  page,
}, testInfo) => {
  await page.goto("/?fixture=shortcut-groups");
  await waitForCaptureReady(page);
  const header = (section: string) =>
    control(page, "button", `sidebar-${section}-toggle`);
  const sections = ["shortcuts", "topics", "feeds", "sites", "tags"];
  const marks = page.getByTestId("sidebar-lists").locator("mark");
  const counts = async () =>
    (
      await page
        .locator("[data-section-count]")
        .evaluateAll((nodes) =>
          nodes.map((node) => Number(node.getAttribute("data-section-count")))
        )
    ).slice(0, sections.length);
  for (const section of sections)
    await expect(header(section)).toHaveText(/ \d+$/);
  const totals = await counts();
  // Filtering lowers some counts and raises none.
  const expectFewer = () =>
    expect
      .poll(async () => {
        const now = await counts();
        return (
          now.some((count, index) => count < totals[index]) &&
          now.every((count, index) => count <= totals[index])
        );
      })
      .toBe(true);
  await openFilterPanel(page);
  await libraryFilter(page).fill("RESEARCH");
  await expectFewer();
  await expect(marks.first()).toHaveText(/^research$/i);
  // The folder name keeps its accessible name around the highlight.
  await expect(
    control(page, "list", "sidebar-shortcuts-list").getByRole("button", {
      name: /^Research/,
    })
  ).toBeVisible();
  await libraryFilter(page).fill("");
  await expect(marks).toHaveCount(0);
  await control(page, "radio", "filter-unread").check();
  await expectFewer();
  await libraryFilter(page).fill("e");
  // Each header stays on one line with its counts.
  for (const section of sections)
    expect((await header(section).boundingBox())!.height).toBe(
      (await header("tags").boundingBox())!.height
    );
  expect(
    await header("shortcuts")
      .locator(".MuiTypography-root")
      .evaluate((node) => node.scrollWidth <= node.clientWidth)
  ).toBe(true);
  await testInfo.attach("header-counts", {
    body: await page.screenshot(),
    contentType: "image/png",
  });
  await libraryFilter(page).fill("");
  await control(page, "radio", "filter-all").check();
  await expect.poll(counts).toEqual(totals);
});

test("filter panel fits a narrow Sidebar in a short window with large text", async ({
  page,
}, testInfo) => {
  await page.setViewportSize({ width: 960, height: 360 });
  await startCapture(page);
  await page.addStyleTag({ content: "html { font-size: 125%; }" });
  await openFilterPanel(page);
  const sidebar = (await page.locator("#sidebar-column").boundingBox())!;
  for (const target of [
    ...(await page.getByRole("radio").all()),
    libraryFilter(page),
  ]) {
    await expect(target).toBeInViewport();
    const box = (await target.boundingBox())!;
    expect(box.x).toBeGreaterThanOrEqual(sidebar.x);
    expect(box.x + box.width).toBeLessThanOrEqual(sidebar.x + sidebar.width);
  }
  await control(page, "radio", "filter-saved").check();
  await expectFilter(page, "saved");
  await testInfo.attach("narrow-filter-panel", {
    body: await page.screenshot(),
    contentType: "image/png",
  });
});

test("unread collection filtering follows live counts and preserves the open Topic", async ({
  page,
}) => {
  await page.goto("/?fixture=shortcut-groups");
  await waitForCaptureReady(page);

  const trigger = control(page, "button", "sidebar-filter-trigger");
  const filter = libraryFilter(page);
  const unread = control(page, "radio", "filter-unread");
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
  await closeFilterPanel(page);
  await expect(topicShortcut).toBeVisible();
  // A folder whose name matches keeps everything inside it.
  await expect(emptyShortcut).toBeVisible();
  await trigger.click();
  await filter.fill("Collection 00");
  await closeFilterPanel(page);
  await expect(topicShortcut).toHaveCount(0);
  // A name that matches stays, whatever the read status of its items.
  await expect(emptyShortcut).toBeVisible();
  await trigger.click();
  await libraryFilter(page).fill("");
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
  await selectFilter(page, "all");
  await expect(
    sites.getByRole("button", { name: "workshop.example", exact: true })
  ).toBeVisible();
  await expect(trigger).toHaveAttribute("aria-label", unfilteredName!);
});

test("Saved and Unread replace each other and each hide collections without matches", async ({
  page,
}, testInfo) => {
  await page.goto("/?fixture=shortcut-groups");
  await waitForCaptureReady(page);

  const trigger = control(page, "button", "sidebar-filter-trigger");
  const unfilteredName = await trigger.getAttribute("aria-label");
  await trigger.click();
  const saved = control(page, "radio", "filter-saved");
  await saved.check();
  await expect(control(page, "radio", "filter-unread")).not.toBeChecked();
  await expect(control(page, "radio", "filter-all")).not.toBeChecked();
  await testInfo.attach("sidebar-filter-saved", {
    body: await page.screenshot(),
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
  await selectFilter(page, "unread");
  await expect(workshop).toHaveCount(0);
  await expect(
    sites.getByRole("button", { name: "fieldnotes.example", exact: true })
  ).toBeVisible();

  await selectFilter(page, "all");
  await expect(workshop).toBeVisible();
  await expect(trigger).toHaveAttribute("aria-label", unfilteredName!);
});

test("every Sidebar count ends in one column, also while filtering", async ({
  page,
}) => {
  await page.goto("/");
  await waitForCaptureReady(page);
  const edges = () =>
    page.evaluate(() =>
      [
        ...document.querySelectorAll(
          "[data-sidebar-section-header] [data-section-count], [data-collection-count]"
        ),
      ].map((count) => Math.round(count.getBoundingClientRect().right))
    );
  const before = await edges();
  // All items, the five headers, and at least one row.
  expect(before.length).toBeGreaterThan(6);
  expect(new Set(before).size).toBe(1);

  await control(page, "button", "sidebar-filter-trigger").click();
  await libraryFilter(page).fill("garden");
  await expect(
    page.locator("[data-section-count][data-matching]").first()
  ).toBeVisible();
  expect(new Set([...before, ...(await edges())]).size).toBe(1);
});

test("section headers offer what they can add in a context menu", async ({
  page,
}) => {
  await page.goto("/");
  await waitForCaptureReady(page);
  const header = (section: string) =>
    control(page, "button", `sidebar-${section}-toggle`);
  const items = page.getByRole("menuitem");
  for (const [section, ids] of [
    ["shortcuts", ["create-folder", "create-smart-folder"]],
    ["topics", ["add-topic"]],
    ["feeds", ["add-feed"]],
  ] as const) {
    const expanded = await header(section).getAttribute("aria-pressed");
    await header(section).click({ button: "right" });
    await expect(items).toHaveCount(ids.length);
    for (const id of ids) await expect(page.getByTestId(id)).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(items).toHaveCount(0);
    await expect(header(section)).toBeFocused();
    await expect(header(section)).toHaveAttribute("aria-pressed", expanded!);
  }
  for (const section of ["sites", "tags"]) {
    await header(section).click({ button: "right" });
    await expect(items).toHaveCount(0);
  }

  await header("topics").focus();
  await page.keyboard.press("Shift+F10");
  await page.getByTestId("add-topic").click();
  await expect(control(page, "textbox", "topic-title")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(header("topics")).toBeFocused();
});
