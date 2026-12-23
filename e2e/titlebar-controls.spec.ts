import {
  waitForCaptureReady,
  control,
  expect,
  startCapture,
  test,
  setSidebarVisible,
  openArticle,
} from "./fixtures";

for (const [section, title] of [
  ["topics", "Everyday discoveries"],
  ["feeds", "Field notes"],
]) {
  for (const rootSize of [16, 20]) {
    test(`collection Edit receives pointer input across its button for ${section} at root size ${rootSize}`, async ({
      page,
    }) => {
      await startCapture(page);
      await page.evaluate((size) => {
        document.documentElement.style.fontSize = `${size}px`;
      }, rootSize);
      await control(page, "button", `sidebar-${section}-toggle`).click();
      await control(page, "list", `sidebar-${section}-list`)
        .getByRole("button", { name: title, exact: true })
        .click();
      const edit = control(page, "button", "edit-collection");
      await expect(edit).toBeVisible();
      expect(
        await edit.evaluate((element) => {
          const box = element.getBoundingClientRect();
          return [0.2, 0.5, 0.8].map((y) =>
            element.contains(
              document.elementFromPoint(
                box.x + box.width / 2,
                box.y + box.height * y
              )
            )
          );
        })
      ).toEqual([true, true, true]);
      await edit.click();
      const dialog = page.getByRole("dialog");
      await expect(dialog).toBeVisible();
      await expect(dialog.getByRole("textbox").first()).toHaveValue(title);
    });
  }
}

for (const width of [960, 720]) {
  test(`responsive refresh stays clear of native traffic-light space at width ${width}`, async ({
    page,
  }, testInfo) => {
    await page.setViewportSize({ width, height: 720 });
    await startCapture(page);
    await setSidebarVisible(page, false);
    await expect(
      control(page, "button", "sidebar-filter-trigger")
    ).not.toBeVisible();
    const refresh = control(page, "button", "refresh-collection");
    const collection = control(page, "combobox", "collection-selector");
    await expect(refresh).toBeVisible();
    await expect(collection).toBeVisible();
    const reserved = (await page
      .getByTestId("traffic-light-spacer")
      .boundingBox())!;
    const button = (await refresh.boundingBox())!;
    const selector = (await collection.boundingBox())!;
    expect(button.x).toBeGreaterThanOrEqual(reserved.x + reserved.width);
    expect(button.x + button.width).toBeLessThanOrEqual(
      selector.x + selector.width
    );
    await refresh.focus();
    await expect(refresh).toBeFocused();
    expect(
      await refresh.evaluate((element) => {
        const box = element.getBoundingClientRect();
        return element.contains(
          document.elementFromPoint(
            box.x + box.width / 2,
            box.y + box.height / 2
          )
        );
      })
    ).toBe(true);
    await refresh.click();
    await expect(collection).toBeVisible();
    const image = testInfo.outputPath(`titlebar-controls-${width}.png`);
    await page.screenshot({ path: image });
    await testInfo.attach("responsive-titlebar", {
      path: image,
      contentType: "image/png",
    });
  });
}

test("disabled responsive refresh keeps its tooltip and traffic-light clearance", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 720 });
  await page.goto("/?scenario=read-only");
  await control(
    page.getByRole("dialog"),
    "button",
    "continue-read-only"
  ).click();
  await waitForCaptureReady(page);
  await setSidebarVisible(page, false);
  await page.setViewportSize({ width: 720, height: 720 });
  const refresh = control(page, "button", "refresh-collection");
  await expect(refresh).toBeDisabled();
  const reserved = (await page
    .getByTestId("traffic-light-spacer")
    .boundingBox())!;
  const button = (await refresh.boundingBox())!;
  expect(button.x).toBeGreaterThanOrEqual(reserved.x + reserved.width);
  await expect(refresh.locator("..")).toHaveAttribute("title", /read-only/);
});

for (const width of [1440, 720]) {
  test(`titlebar receives blank-area clicks over every column at width ${width}`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 900 });
    await startCapture(page);
    if (width === 720) await setSidebarVisible(page, false);
    await openArticle(page, "A garden for every season");
    const bar = page.getByTestId("traffic-light-spacer").locator("..");
    expect(
      await bar.evaluate((element) => {
        const barBox = element.getBoundingClientRect();
        const columns = [
          document.getElementById("sidebar-column"),
          document.getElementById("entity-list-column"),
          document.querySelector('[data-testid="reading-space"]'),
        ].filter(
          (column): column is HTMLElement => column instanceof HTMLElement
        );
        return columns
          .filter((column) => column.getBoundingClientRect().width > 0)
          .map((column) => {
            const box = column.getBoundingClientRect();
            return element.contains(
              document.elementFromPoint(box.x + box.width / 2, barBox.y + 8)
            );
          });
      })
    ).toEqual(width === 1440 ? [true, true, true] : [true, true]);
    // Positioned resize handles must stay above the drag surface.
    for (const id of width === 1440
      ? ["sidebar-column-resize", "entity-list-column-resize"]
      : ["entity-list-column-resize"]) {
      const handle = page.getByTestId(id);
      expect(
        await handle.evaluate((element) => {
          const box = element.getBoundingClientRect();
          return element.contains(
            document.elementFromPoint(box.x + box.width / 2, box.y + 8)
          );
        })
      ).toBe(true);
    }
  });
}

for (const width of [1440, 720]) {
  for (const rootSize of [16, 20]) {
    test(`no drag surface covers a top-row control at width ${width} and root size ${rootSize}`, async ({
      page,
    }) => {
      await page.setViewportSize({ width, height: 900 });
      await startCapture(page);
      if (width === 720) await setSidebarVisible(page, false);
      await openArticle(page, "A garden for every season");
      await page.evaluate((size) => {
        document.documentElement.style.fontSize = `${size}px`;
      }, rootSize);
      // The reload control appears once the article has loaded.
      await expect(
        control(page.getByTestId("reading-space"), "button", "refresh")
      ).toBeVisible();
      if (width === 1440) {
        await control(page, "button", "search").click();
        // Wait for the panel to finish covering the end of the toolbar.
        await expect
          .poll(async () =>
            page.locator('input[name="search-query"]:visible').boundingBox()
          )
          .not.toBeNull();
      }

      const covered = () =>
        page.evaluate(() => {
          const bar = document
            .querySelector('[data-testid="traffic-light-spacer"]')!
            .parentElement!.getBoundingClientRect();
          const panel = document
            .querySelector('[data-testid="search-inline"]')
            ?.getBoundingClientRect();
          const controls = [
            ...document.querySelectorAll<HTMLElement>(
              'button:not(:disabled), input:not([type="radio"]), [role="combobox"]'
            ),
          ].filter((element) => {
            const box = element.getBoundingClientRect();
            return (
              box.width > 1 &&
              box.top < bar.bottom &&
              box.right <= window.innerWidth &&
              element.checkVisibility({ visibilityProperty: true }) &&
              !element.closest("[inert], [aria-hidden='true']") &&
              // The open Search panel deliberately covers what is behind it.
              !(
                panel?.width &&
                box.x + box.width / 2 >= panel.x &&
                !element.closest('[data-testid="search-inline"]')
              )
            );
          });
          return {
            checked: controls.length,
            covered: controls
              .filter((element) => {
                const box = element.getBoundingClientRect();
                const hit = document.elementFromPoint(
                  box.x + box.width / 2,
                  box.y + 2
                );
                const field = element.closest(".MuiInputBase-root") ?? element;
                return !field.contains(hit);
              })
              .map(
                (element) =>
                  element.getAttribute("aria-label") ??
                  element.getAttribute("data-testid") ??
                  element.outerHTML.slice(0, 120)
              ),
          };
        });

      await expect.poll(async () => (await covered()).covered).toEqual([]);
      expect((await covered()).checked).toBeGreaterThanOrEqual(3);
    });
  }
}

test("the drag surface is as tall as a toolbar row", async ({ page }) => {
  await startCapture(page);
  const bar = (await page
    .getByTestId("traffic-light-spacer")
    .locator("..")
    .boundingBox())!;
  const back = (await control(page, "button", "back").boundingBox())!;
  // The toolbar leaves the same space below its controls at every width.
  expect(bar.height).toBe(back.y + 32 + 10);
});
