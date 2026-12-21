import {
  articleButton,
  control,
  expect,
  selectFilter,
  startCapture,
  test,
} from "./fixtures";

test("the All items list groups rows under one date heading that is not a focus stop", async ({
  page,
}) => {
  await startCapture(page);
  await selectFilter(page, "all");

  const list = page.getByTestId("entity-list-scroller");
  const heading = list.getByRole("heading", { level: 3 });
  await expect(heading).toHaveCount(1);
  await expect(heading).toHaveText("Thursday, January 15");
  await expect(heading).not.toHaveAttribute("tabindex", /.*/);

  const first = articleButton(page, "A garden for every season");
  await first.focus();
  await page.keyboard.press("ArrowDown");
  await expect(articleButton(page, "Following the water")).toBeFocused();
  await expect(articleButton(page, "Following the water")).toBeVisible();
});

test("a Topic groups by date only while sorted by most recent", async ({
  page,
}) => {
  await startCapture(page, "light", "topic-matches");
  await selectFilter(page, "all");
  await control(page, "button", "sidebar-topics-toggle").click();
  await control(page, "list", "sidebar-topics-list")
    .getByRole("button", { name: "Everyday discoveries", exact: true })
    .click();

  const list = page.getByTestId("entity-list-scroller");
  await expect(list.getByRole("button")).not.toHaveCount(0);
  await expect(list.getByRole("heading", { level: 3 })).toHaveCount(0);
  await page.getByRole("combobox", { name: "Topic sort" }).click();
  await page.getByRole("option", { name: "Sort by most recent" }).click();
  await expect(list.getByRole("heading", { level: 3 })).toHaveCount(1);
  await page.getByRole("combobox", { name: "Topic sort" }).click();
  await page.getByRole("option", { name: "Sort by most relevant" }).click();
  await expect(list.getByRole("heading", { level: 3 })).toHaveCount(0);
  await expect(list.getByRole("button")).not.toHaveCount(0);
});
