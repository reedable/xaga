import {
  control,
  expect,
  openArticle,
  reader,
  setSidebarVisible,
  startCapture,
  test,
} from "./fixtures";

const garden = "A garden for every season";

test("article comments save on target changes and Escape restores the opening value", async ({
  page,
}) => {
  await startCapture(page);
  await openArticle(page, garden);
  await control(page, "tab", "inspector-comment").click();
  const field = control(page, "textbox", "inspector-comment");
  await field.fill("Garden observations");
  await openArticle(page, "Following the water");
  await expect(field).toHaveValue("");
  await field.fill("Discard this draft");
  await field.press("Escape");
  await expect(field).toHaveValue("");
  await openArticle(page, garden);
  await expect(field).toHaveValue("Garden observations");
  await field.fill("");
  await field.press("Tab");
  await openArticle(page, "Following the water");
  await openArticle(page, garden);
  await expect(field).toHaveValue("");
});

test("the tooltip and Inspector share passage comments while keeping the article comment separate", async ({
  page,
}) => {
  await startCapture(page);
  await openArticle(page, garden);
  await control(page, "tab", "inspector-comment").click();
  const articleComment = control(page, "textbox", "inspector-comment");
  await articleComment.fill("Whole article comment");
  await articleComment.press("Tab");

  const paragraph = reader(page).locator("article p").first();
  await paragraph.click({ clickCount: 3 });
  await control(page, "button", "blue").click();
  const tooltip = control(page, "textbox", "annotation-comment");
  const mark = reader(page).locator("mark").first();
  const id = await mark.getAttribute("data-ann-id");
  await tooltip.fill("From the tooltip");
  await control(page, "button", "annotation-details").click();

  const drawer = page.getByRole("dialog");
  await control(drawer, "tab", "inspector-comment").click();
  const passageComment = control(drawer, "textbox", "inspector-comment");
  await expect(passageComment).toHaveValue("From the tooltip");
  await passageComment.fill("First edit");
  await passageComment.press("Tab");
  await passageComment.fill("Latest Inspector edit");
  await control(drawer, "button", "close-details").click();
  await expect(tooltip).toHaveValue("Latest Inspector edit");
  await expect(mark).toHaveAttribute("data-ann-id", id!);
  await expect(control(page, "button", "blue")).toHaveAttribute(
    "aria-pressed",
    "true"
  );

  await tooltip.fill("");
  await control(page, "button", "annotation-details").click();
  await expect(passageComment).toHaveValue("");
  await passageComment.fill("Will be cleared");
  await passageComment.press("Tab");
  await passageComment.fill("");
  await control(drawer, "button", "close-details").click();
  await expect(tooltip).toHaveValue("");
  await expect(articleComment).toHaveValue("Whole article comment");
});

test("read-only inspection displays comments in both surfaces", async ({
  page,
}) => {
  await page.setViewportSize({ width: 700, height: 900 });
  await page.goto("/?scenario=read-only");
  await control(
    page.getByRole("dialog"),
    "button",
    "continue-read-only"
  ).click();
  await expect(page.locator("html")).toHaveAttribute(
    "data-capture-ready",
    "true"
  );
  await setSidebarVisible(page, false);
  await control(page, "button", "filter-all").click();
  await openArticle(page, "Making room for a workshop");
  await reader(page).locator("mark").first().click();
  const tooltip = control(page, "textbox", "annotation-comment");
  await expect(tooltip).toHaveJSProperty("readOnly", true);
  const saved = await tooltip.inputValue();
  await control(page, "button", "annotation-details").click();
  const drawer = page.getByRole("dialog");
  await control(drawer, "tab", "inspector-comment").click();
  const field = control(drawer, "textbox", "inspector-comment");
  await expect(field).toHaveJSProperty("readOnly", true);
  await expect(field).toHaveValue(saved);
});
