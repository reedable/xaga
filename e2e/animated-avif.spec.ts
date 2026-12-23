import { readFile } from "node:fs/promises";
import { test, expect } from "./fixtures";

test("local AVIF bytes animate through the reader pipeline without fetching images", async ({
  page,
}) => {
  const bytes = await readFile("src-tauri/tests/fixtures/animated.avif");
  const data = `data:image/avif;base64,${bytes.toString("base64")}`;
  await page.goto("/");
  await expect(page.locator("html")).toHaveAttribute(
    "data-capture-ready",
    "true"
  );
  const requests: string[] = [];
  page.on("request", (request) => {
    if (request.resourceType() === "image") requests.push(request.url());
  });
  const resolved = await page.evaluate(async (data) => {
    const pipelinePath = "/src/text/markdownPipeline.ts";
    const imagesPath = "/src/text/prepareEntryImages.ts";
    const readerPath = "/src/text/buildEntryHtml.ts";
    const { markdownToHtml } = await import(pipelinePath);
    const { prepareEntryImages } = await import(imagesPath);
    const { buildEntryHtml } = await import(readerPath);
    let resolved: string[] = [];
    const html = await markdownToHtml(
      "![Animation](../images/article/fixture.avif)"
    );
    const prepared = await prepareEntryImages(
      html,
      "article",
      async (_id: string, refs: string[]) => {
        resolved = refs;
        return refs.map(() => data);
      }
    );
    const frame = document.createElement("iframe");
    frame.dataset.testid = "avif-reader";
    frame.setAttribute("sandbox", "allow-scripts");
    frame.style.cssText =
      "position:fixed;inset:0;width:400px;height:300px;z-index:9999;background:white";
    frame.src = URL.createObjectURL(
      new Blob(
        [
          buildEntryHtml(prepared, "Animation", {
            themeMode: "light",
            palette: { xaga: true },
            fontFamily: "system",
            fontSize: 16,
            lineHeight: 1.5,
          }),
        ],
        { type: "text/html" }
      )
    );
    document.body.append(frame);
    return resolved;
  }, data);
  expect(resolved).toEqual(["../images/article/fixture.avif"]);
  const image = page
    .frameLocator('[data-testid="avif-reader"]')
    .getByRole("img");
  await expect(image).toBeVisible();
  await expect
    .poll(() => image.evaluate((image: HTMLImageElement) => image.naturalWidth))
    .toBe(16);
  const first = await image.screenshot({ animations: "allow" });
  await expect
    .poll(
      async () => {
        const next = await image.screenshot({ animations: "allow" });
        return next.equals(first);
      },
      { intervals: [50, 75, 100], timeout: 5000 }
    )
    .toBe(false);
  expect(
    requests.filter(
      (url) => !url.startsWith("data:") && !url.startsWith("blob:")
    )
  ).toEqual([]);
});
