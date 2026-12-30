import {
  control,
  expect,
  openArticle,
  shareAction,
  startCapture,
  test,
} from "./fixtures";

test("the Empty Trash alert says what is deleted and what stays", async ({
  page,
}) => {
  await startCapture(page);
  await openArticle(page, "A garden for every season");
  await shareAction(page, "move-article-to-trash");
  await expect(control(page, "button", "restore-article")).toBeVisible();
  await control(page, "button", "trash").click();
  await control(page, "button", "empty-trash").click();
  await expect(page.getByRole("dialog")).toContainText(
    "1 article, its annotations, and its reading history will be permanently deleted. The rest of your library will stay."
  );
});
