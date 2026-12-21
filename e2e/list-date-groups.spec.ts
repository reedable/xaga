import {
  articleButton,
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
