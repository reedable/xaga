import {
  articleButton,
  control,
  expect,
  expectFilter,
  setSidebarVisible,
  openArticle,
  reader,
  selectFilter,
  shareAction,
  startCapture,
  test,
  waitForCaptureReady,
  closeTagMatches,
  libraryFilter,
} from "./fixtures";

for (const theme of ["light", "dark"] as const) {
  test(`filter panel retains and clears filtering in ${theme} theme`, async ({
    page,
  }, testInfo) => {
    await startCapture(page, theme);
    const filter = libraryFilter(page);
    const topic = control(page, "list", "sidebar-favorites-list").getByRole(
      "button",
      { name: "Everyday discoveries", exact: true }
    );
    await expect(topic).toBeVisible();
    // The panel is open from the start, but the field does not take the focus.
    await expect(filter).toBeVisible();
    await expect(filter).not.toBeFocused();
    await filter.focus();
    await expect(filter).toHaveAccessibleName(/\S/);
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
    // Escape leaves the panel open and keeps the text.
    await closeTagMatches(page);
    await page.keyboard.press("Escape");
    await expect(filter).toBeFocused();
    await expect(topic).toHaveCount(0);
    await expect(control(page, "button", "all-items")).toBeVisible();
    await expect(filter).toHaveValue("no matching collection");
    await libraryFilter(page).fill("");
    await expect(filter).toBeEmpty();
    await expect(filter).toBeFocused();
    await expect(topic).toBeVisible();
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
  });
}

test("headers count matches and names highlight them", async ({
  page,
}, testInfo) => {
  await page.goto("/?fixture=favorite-groups");
  await waitForCaptureReady(page);
  const header = (section: string) =>
    control(page, "button", `sidebar-${section}-toggle`);
  const sections = ["favorites", "topics", "feeds", "sites", "tags"];
  const marks = page.getByTestId("sidebar-lists").locator("mark");
  const counts = page.locator("[data-section-count]");
  // Without the library filter, the headers show no numbers.
  await expect(header("favorites")).toBeVisible();
  await expect(counts).toHaveCount(0);
  await libraryFilter(page).fill("RESEARCH");
  await expect(counts).toHaveCount(sections.length);
  for (const section of sections)
    await expect(header(section)).toHaveText(/ \d+$/);
  // Pointing at a header shows its chevron in place of the number.
  const topics = header("topics");
  await expect(topics.locator("svg")).toBeHidden();
  await topics.hover();
  await expect(topics.locator("svg")).toBeVisible();
  await expect(topics.locator("[data-section-count]")).toBeHidden();
  await expect(marks.first()).toHaveText(/^research$/i);
  // The folder name keeps its accessible name around the highlight.
  await expect(
    control(page, "list", "sidebar-favorites-list").getByRole("button", {
      name: /^Research/,
    })
  ).toBeVisible();
  await libraryFilter(page).fill("");
  await expect(marks).toHaveCount(0);
  await control(page, "radio", "filter-unread").check();
  await expect(counts).toHaveCount(0);
  await libraryFilter(page).fill("e");
  await expect(counts).toHaveCount(sections.length);
  // Each header stays on one line with its counts.
  for (const section of sections)
    expect((await header(section).boundingBox())!.height).toBe(
      (await header("tags").boundingBox())!.height
    );
  expect(
    await header("favorites")
      .locator(".MuiTypography-root")
      .evaluate((node) => node.scrollWidth <= node.clientWidth)
  ).toBe(true);
  await testInfo.attach("header-counts", {
    body: await page.screenshot(),
    contentType: "image/png",
  });
  await libraryFilter(page).fill("");
  await control(page, "radio", "filter-all").check();
  await expect(counts).toHaveCount(0);
});

test("filter panel fits a narrow Sidebar in a short window with large text", async ({
  page,
}, testInfo) => {
  await page.setViewportSize({ width: 960, height: 360 });
  await startCapture(page);
  await page.addStyleTag({ content: "html { font-size: 125%; }" });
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
  await page.goto("/?fixture=favorite-groups");
  await waitForCaptureReady(page);

  const filter = libraryFilter(page);
  const unread = control(page, "radio", "filter-unread");
  const favorites = control(page, "list", "sidebar-favorites-list");
  const topicTitle = "Everyday discoveries";
  const topicFavorite = favorites.getByRole("button", {
    name: topicTitle,
    exact: true,
  });
  const emptyFavorite = favorites.getByRole("button", {
    name: "Collection 00",
    exact: true,
  });
  await expect(emptyFavorite).toBeVisible();
  await expect(unread).not.toBeChecked();
  await expect(unread).toHaveAccessibleName(/\S/);
  await unread.focus();
  await page.keyboard.press("Space");
  await expect(unread).toBeChecked();
  await expect(topicFavorite).toBeVisible();
  await expect(emptyFavorite).toHaveCount(0);
  await expect(
    favorites.locator('[data-favorite-group="methods"]')
  ).toHaveCount(0);
  await expect(control(page, "button", "all-items")).toBeVisible();

  await filter.fill("Research");
  await closeTagMatches(page);
  await expect(topicFavorite).toBeVisible();
  // A folder whose name matches keeps everything inside it.
  await expect(emptyFavorite).toBeVisible();
  await filter.fill("Collection 00");
  await closeTagMatches(page);
  await expect(topicFavorite).toHaveCount(0);
  // A name that matches stays, whatever the read status of its items.
  await expect(emptyFavorite).toBeVisible();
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
  // The Topic has nothing unread, and keeps its place without a number.
  const count = topic.locator("..").locator("[data-collection-count]");
  await expect(count).toHaveCount(0);
  await expect(topic).toHaveAttribute("aria-current", "true");
  await expect(articleButton(page, "Following the water")).toHaveCount(0);
  await expect(articleButton(page, garden)).toBeVisible();

  await shareAction(page, "toggle-read");
  await expect(count).toHaveCount(1);
  await shareAction(page, "toggle-read");
  await expect(count).toHaveCount(0);
  await expect(topic).toBeVisible();
  // It leaves when the filter changes, and the article stays open.
  await selectFilter(page, "all");
  await selectFilter(page, "unread");
  await expect(topic).toHaveCount(0);
  await expect(page).toHaveURL(articleUrl);
  await expect(reader(page).getByRole("heading", { level: 1 })).toHaveText(
    garden
  );
  await control(page, "button", "sidebar-favorites-toggle").click();
  await expect(
    favorites.locator('[data-favorite-group="research"]')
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
});

test("Saved and Unread replace each other and each hide collections without matches", async ({
  page,
}, testInfo) => {
  await page.goto("/?fixture=favorite-groups");
  await waitForCaptureReady(page);

  const saved = control(page, "radio", "filter-saved");
  await saved.check();
  await expect(control(page, "radio", "filter-unread")).not.toBeChecked();
  await expect(control(page, "radio", "filter-all")).not.toBeChecked();
  await testInfo.attach("sidebar-filter-saved", {
    body: await page.screenshot(),
    contentType: "image/png",
  });

  const favorites = control(page, "list", "sidebar-favorites-list");
  await expect(
    favorites.getByRole("button", { name: "Everyday discoveries", exact: true })
  ).toBeVisible();
  await expect(
    favorites.getByRole("button", { name: "Collection 00", exact: true })
  ).toHaveCount(0);
  await expect(
    favorites.locator('[data-favorite-group="methods"]')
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
  // All Items and at least one row.
  expect(before.length).toBeGreaterThan(1);
  expect(new Set(before).size).toBe(1);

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
    ["favorites", ["create-folder", "create-smart-folder"]],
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
