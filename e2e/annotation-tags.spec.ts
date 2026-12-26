import {
  selectFilterFromMenu,
  selectFilter,
  waitForCaptureReady,
  control,
  setSidebarVisible,
  test,
  expect,
  startCapture,
  openArticle,
  reader,
} from "./fixtures";

const garden = "A garden for every season";

test("assigns Annotation tags, browses the passage, and retains tags through recoloring", async ({
  page,
}) => {
  await startCapture(page);
  await openArticle(page, garden);
  await reader(page).locator("article p").first().click({ clickCount: 3 });
  await control(page, "button", "violet").click();
  await control(page, "button", "annotation-details").click();
  const drawer = page.getByRole("dialog");
  await control(drawer, "tab", "inspector-tags").click();
  const tags = control(drawer, "group", "annotation-tags");
  const projects = tags.getByRole("button", { name: "Projects", exact: true });
  await projects.focus();
  await page.keyboard.press("Enter");
  await expect(projects).toHaveAttribute("aria-pressed", "true");
  await control(drawer, "textbox", "tag-search").fill("Passages");
  await control(drawer, "button", "create-tag").click();
  await expect(
    tags.getByRole("button", { name: "Passages", exact: true })
  ).toHaveAttribute("aria-pressed", "true");
  await control(drawer, "button", "close-details").click();
  await control(page, "button", "red").click();
  await control(page, "button", "annotation-details").click();
  await expect(
    drawer.getByRole("button", { name: "Passages", exact: true })
  ).toHaveAttribute("aria-pressed", "true");
  await control(drawer, "button", "close-details").click();
  await control(page, "button", "sidebar-tags-toggle").click();
  const tagRow = control(page, "list", "sidebar-tags-list").getByRole(
    "button",
    { name: "Passages", exact: true }
  );
  await tagRow.click();
  await selectFilter(page, "all");
  const passage = page.getByRole("button", { name: /^Small changes/ });
  await expect(passage).toBeVisible();
  await passage.click();
  await expect(passage).toHaveClass(/Mui-selected/);
  await expect(reader(page).getByRole("heading", { level: 1 })).toHaveText(
    garden
  );
  await expect(tagRow).toHaveAttribute("aria-current", "true");
});

test("shows annotation assignments read-only in the narrow drawer", async ({
  page,
}) => {
  await page.setViewportSize({ width: 700, height: 900 });
  await page.goto("/?scenario=read-only");
  await control(
    page.getByRole("dialog"),
    "button",
    "continue-read-only"
  ).click();
  await waitForCaptureReady(page);
  await setSidebarVisible(page, false);
  await selectFilterFromMenu(page, "all");
  await openArticle(page, "Making room for a workshop");
  await reader(page).locator("mark").first().click();
  const opener = control(page, "button", "annotation-details");
  await opener.click();
  const drawer = page.getByRole("dialog");
  await control(drawer, "tab", "inspector-tags").click();
  const projects = control(drawer, "group", "annotation-tags").getByRole(
    "button",
    { name: "Projects", exact: true }
  );
  await expect(projects).toHaveAttribute("aria-pressed", "true");
  await expect(projects).toBeDisabled();
  await control(drawer, "textbox", "tag-search").fill("Read only");
  await expect(control(drawer, "button", "create-tag")).toBeDisabled();
  await page.keyboard.press("Escape");
  await expect(opener).toBeFocused();
});

test("assigns with Return and creates only with Command-Return", async ({
  page,
}) => {
  await startCapture(page);
  await openArticle(page, garden);
  await control(page, "tab", "inspector-tags").click();
  const tags = control(page, "group", "annotation-tags");
  const field = control(page, "textbox", "tag-search");
  const tag = (name: string) => tags.getByRole("button", { name, exact: true });
  for (const name of ["json", "js"]) {
    await field.fill(name);
    await field.press("Meta+Enter");
    await expect(tag(name)).toHaveAttribute("aria-pressed", "true");
    await expect(field).toHaveValue("");
    await expect(field).toBeFocused();
    await tag(name).click();
    await expect(tag(name)).toHaveAttribute("aria-pressed", "false");
  }
  await field.fill("j");
  await field.press("Enter");
  await expect(field).toHaveValue("j");
  await field.fill("js");
  await field.press("Enter");
  await expect(field).toHaveValue("");
  await expect(tag("js")).toHaveAttribute("aria-pressed", "true");
  await expect(tag("json")).toHaveAttribute("aria-pressed", "false");
  await field.fill("jso");
  await field.press("Enter");
  await expect(field).toHaveValue("");
  await expect(field).toBeFocused();
  await expect(tag("json")).toHaveAttribute("aria-pressed", "true");
  await expect(tag("jso")).toHaveCount(0);
});

test("renames and deletes a tag from its chip's context menu", async ({
  page,
}) => {
  await startCapture(page);
  await openArticle(page, garden);
  await control(page, "tab", "inspector-tags").click();
  const tags = control(page, "group", "annotation-tags");
  const tag = (name: string) => tags.getByRole("button", { name, exact: true });
  const field = control(page, "textbox", "tag-search");
  await field.fill("Gardn");
  await field.press("Meta+Enter");
  await expect(tag("Gardn")).toHaveAttribute("aria-pressed", "true");

  await tag("Gardn").click({ button: "right" });
  await expect(page.getByRole("menuitem")).toHaveText([
    "Edit Tag…",
    "Export Articles…",
  ]);
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("edit-tag")).toHaveCount(0);
  await expect(tag("Gardn")).toBeFocused();
  await expect(tag("Gardn")).toHaveAttribute("aria-pressed", "true");

  await page.keyboard.press("Shift+F10");
  await page.getByTestId("edit-tag").click();
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("textbox", { name: "Tag name" }).fill("Garden");
  await dialog.getByTestId("rename").click();
  await expect(dialog).toHaveCount(0);
  await expect(tag("Garden")).toHaveAttribute("aria-pressed", "true");
  await expect(tag("Gardn")).toHaveCount(0);

  await tag("Garden").click({ button: "right" });
  await page.getByTestId("edit-tag").click();
  await page.getByTestId("delete-tag").click();
  await page.getByTestId("confirm-delete").click();
  await expect(tag("Garden")).toHaveCount(0);
  await expect(page.getByRole("dialog")).toHaveCount(0);
});

test("shows the Tags in a hidden Sidebar from the Inspector", async ({
  page,
}) => {
  await startCapture(page);
  await openArticle(page, garden);
  await setSidebarVisible(page, false);
  await control(page, "tab", "inspector-tags").click();
  const toggle = page.getByTestId("sidebar-tags-toggle");
  for (let visit = 0; visit < 2; visit++) {
    await control(page, "button", "show-tags-in-sidebar").click();
    await expect(toggle).toBeFocused();
    await expect(toggle).toHaveAttribute("aria-pressed", "true");
  }
});

test("closes what covers the Sidebar before showing its Tags", async ({
  page,
}) => {
  await startCapture(page);
  await openArticle(page, garden);
  await setSidebarVisible(page, false);
  await page.setViewportSize({ width: 700, height: 900 });
  await control(page, "button", "article-details").click();
  const drawer = page.getByRole("dialog", { name: "Article details" });
  await control(drawer, "tab", "inspector-tags").click();
  await control(drawer, "button", "show-tags-in-sidebar").click();
  await expect(drawer).toHaveCount(0);
  await expect(page.getByTestId("sidebar-tags-toggle")).toBeFocused();
  await expect(page.getByTestId("article-pane")).toHaveAttribute(
    "data-presentation",
    "drawer"
  );
  await expect(page.getByTestId("article-backdrop")).toBeHidden();
  await control(page, "list", "sidebar-tags-list")
    .getByRole("button", { name: "Projects", exact: true })
    .click({ button: "right" });
  await expect(page.getByTestId("edit-tag")).toBeVisible();
});

test("groups Article tags and keeps chips from shifting when selected", async ({
  page,
}) => {
  await startCapture(page);
  await openArticle(page, garden);
  await control(page, "tab", "inspector-tags").click();
  const tags = control(page, "group", "annotation-tags");
  for (const name of ["Apple", "Apricot", "#hash", "2nd"]) {
    await control(page, "textbox", "tag-search").fill(name);
    await control(page, "button", "create-tag").click();
    await expect(
      tags.getByRole("button", { name, exact: true })
    ).toHaveAttribute("aria-pressed", "true");
  }
  await control(page, "textbox", "tag-search").fill("");
  await expect(tags.getByRole("button")).toHaveText([
    "#hash",
    "2nd",
    "Apple",
    "Apricot",
    "Outdoors",
    "Projects",
  ]);
  await expect(tags.locator("div")).toHaveText(["#", "0–9", "A–Z"]);
  const spacing = await tags.evaluate((group) => {
    const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
    const rowGap = parseFloat(getComputedStyle(group).rowGap) / rem;
    const items = [...group.children];
    const gaps = items.flatMap((item, index) => {
      const before = items[index - 1];
      const after = items[index + 1];
      if (item.tagName !== "DIV" || !before || !after) return [];
      return {
        above:
          (item.getBoundingClientRect().top -
            before.getBoundingClientRect().bottom) /
          rem,
        below:
          (after.getBoundingClientRect().top -
            item.getBoundingClientRect().bottom) /
          rem,
      };
    });
    return { rowGap, gaps };
  });
  expect(spacing.gaps).toHaveLength(2);
  for (const { above, below } of spacing.gaps) {
    expect(below).toBeGreaterThan(spacing.rowGap);
    expect(above).toBeGreaterThan(below);
  }
  await expect(tags.locator("svg")).toHaveCount(0);
  const borderWidth = () =>
    tags
      .getByRole("button", { name: "Apple", exact: true })
      .evaluate((item) => parseFloat(getComputedStyle(item).borderTopWidth));
  const assignedBorder = await borderWidth();
  const apple = tags.getByRole("button", { name: "Apple", exact: true });
  const apricot = tags.getByRole("button", { name: "Apricot", exact: true });
  const geometry = async () =>
    tags.getByRole("button").evaluateAll((items) =>
      items.map((item) => {
        const box = item.getBoundingClientRect();
        const span = item.querySelector("span")!;
        const label = span.getBoundingClientRect();
        const padding = parseFloat(getComputedStyle(span).paddingLeft);
        return {
          name: item.textContent,
          left: box.left,
          top: box.top,
          width: box.width,
          text: label.left + padding - box.left,
        };
      })
    );
  const before = await geometry();
  await apple.click();
  await expect(apple).toHaveAttribute("aria-pressed", "false");
  expect(await borderWidth()).toBeLessThan(assignedBorder);
  expect(await geometry()).toEqual(before);
  await apple.click();
  await expect(apple).toHaveAttribute("aria-pressed", "true");
  expect(await geometry()).toEqual(before);
  await expect(apricot).toHaveAttribute("aria-pressed", "true");
  const rows = await tags
    .getByRole("button")
    .evaluateAll((items) =>
      items.map((item) => Math.round(item.getBoundingClientRect().top))
    );
  expect(new Set(rows).size).toBeGreaterThanOrEqual(4);
});
