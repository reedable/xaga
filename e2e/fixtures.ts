import { writeFile } from "node:fs/promises";
import {
  test as base,
  expect,
  type Locator,
  type Page,
} from "@playwright/test";

/**
 * When every test starts, in the time zone that `playwright.config.ts` sets. Dates in
 * the app depend on the current day and year, so the real date must not reach it. Noon
 * keeps a test away from midnight, and the fixtures' dates are earlier in the same year.
 */
export const testStart = new Date("2026-12-30T12:00:00Z");

/**
 * Moves the page's date by `offset` milliseconds. Playwright's clock would also replace
 * the timers and animation frames, which the tests of transitions need to be real.
 */
function shiftDate(offset: number) {
  const realNow = Date.now.bind(Date);
  Date.now = () => realNow() + offset;
  globalThis.Date = new Proxy(Date, {
    construct: (target, args, newTarget) =>
      Reflect.construct(target, args.length ? args : [target.now()], newTarget),
    apply: (target) => new target(target.now()).toString(),
  });
}

export const test = base.extend<{ browserDiagnostics: void }>({
  browserDiagnostics: [
    async ({ page, context, baseURL }, use, testInfo) => {
      // Time passes normally from here, in every page of the context.
      await context.addInitScript(shiftDate, testStart.getTime() - Date.now());
      const log: { kind: string; message: string }[] = [];
      const errors: string[] = [];
      const remote: string[] = [];
      page.on("pageerror", (error) => {
        errors.push(error.message);
        log.push({ kind: "pageerror", message: error.stack ?? error.message });
      });
      page.on("console", (message) => {
        if (message.type() === "error" || message.type() === "warning")
          log.push({ kind: message.type(), message: message.text() });
      });
      page.on("requestfailed", (request) =>
        log.push({
          kind: "requestfailed",
          message: `${request.url()}: ${request.failure()?.errorText}`,
        })
      );
      await context.route("**/*", async (route) => {
        const url = new URL(route.request().url());
        if (
          url.origin === new URL(baseURL!).origin ||
          url.protocol === "data:" ||
          url.protocol === "blob:"
        ) {
          await route.continue();
        } else {
          remote.push(url.href);
          log.push({ kind: "remote-request", message: url.href });
          await route.abort("blockedbyclient");
        }
      });
      await use();
      try {
        expect(remote, "No external network requests are allowed").toEqual([]);
        expect(errors, "No unhandled browser errors are allowed").toEqual([]);
      } finally {
        if (
          testInfo.status !== testInfo.expectedStatus ||
          remote.length ||
          errors.length
        ) {
          const logPath = testInfo.outputPath("browser-log.json");
          await writeFile(logPath, JSON.stringify(log, null, 2));
          await testInfo.attach("browser-log", {
            path: logPath,
            contentType: "application/json",
          });
          if (!page.isClosed()) {
            const screenshotPath = testInfo.outputPath("browser-failure.png");
            await page.screenshot({ path: screenshotPath });
            await testInfo.attach("browser-failure", {
              path: screenshotPath,
              contentType: "image/png",
            });
          }
        }
      }
    },
    { auto: true },
  ],
});

export { expect };

/** Scroll the actual collection viewport so virtual rows mount before locating them. */
export async function scrollSidebarList(
  page: Page,
  section: string,
  edge: "top" | "bottom"
) {
  const list = page.getByTestId(`sidebar-${section}-list`);
  // Its viewport is still changing during the section's opening transition.
  await expect(
    // The nearest one: the Sidebar's own width Collapse is another ancestor.
    list.locator('xpath=ancestor::*[contains(@class, "MuiCollapse-root")][1]')
  ).toHaveClass(/MuiCollapse-entered/);
  await list.evaluate((list, edge) => {
    let viewport = list.parentElement;
    while (viewport && getComputedStyle(viewport).overflowY !== "auto") {
      viewport = viewport.parentElement;
    }
    if (!viewport) throw new Error("Sidebar scroll viewport not found");
    viewport.scrollTop = edge === "top" ? 0 : viewport.scrollHeight;
  }, edge);
}

/** Startup shares the test's total budget; behavior assertions keep their own deadline. */
export async function waitForCaptureReady(page: Page) {
  await page
    .locator('html[data-capture-ready="true"]')
    .waitFor({ state: "attached" });
}

export async function startCapture(
  page: Page,
  theme: "light" | "dark" = "light",
  scenario?: string
) {
  const params = new URLSearchParams({ theme });
  if (scenario) params.set("scenario", scenario);
  await page.goto(`/?${params}`);
  await waitForCaptureReady(page);
  await expect(
    page.getByRole("button", {
      name: "A garden for every season",
      exact: false,
    })
  ).toBeVisible();
}

export function articleButton(page: Page, title: string) {
  return page.getByRole("button", { name: new RegExp(`^${title} `) });
}

export function reader(page: Page) {
  return page.frameLocator('[data-testid="entry-reader"]');
}

export async function openArticle(page: Page, title: string) {
  await articleButton(page, title).click();
  await expect(reader(page).getByRole("heading", { level: 1 })).toHaveText(
    title
  );
  await expect(control(page, "button", "share")).toBeEnabled();
}

export async function shareAction(page: Page, name: string) {
  await control(page, "button", "share").click();
  await control(page, "menuitem", name).click();
}

/** Resolve a control by role and stable identity, including labeled form wrappers. */
export function control(
  scope:
    | Page
    | import("@playwright/test").Locator
    | import("@playwright/test").FrameLocator,
  role: Parameters<Page["getByRole"]>[0],
  identity: string,
  includeHidden = false
) {
  const target = scope.locator(
    `[data-testid="${identity}"], [name="${identity}"], [data-color="${identity}"]`
  );
  return scope
    .getByRole(role, { includeHidden })
    .and(target.or(target.getByRole(role, { includeHidden })));
}

/** The one choice that filters both Sidebar collections and the open list. */
type CollectionFilter = "unread" | "saved" | "all";

/** Choose the filter in the Sidebar, as a person would. */
export async function selectFilter(page: Page, filter: CollectionFilter) {
  await control(page, "radio", `filter-${filter}`).check();
}

/** Close the list of tag matches, which would cover the Sidebar. */
export async function closeTagMatches(page: Page) {
  await page.keyboard.press("Escape");
  await expect(page.getByRole("listbox")).toHaveCount(0);
}

/** The Filter library input, whether or not Tags are offered. */
export function libraryFilter(page: Page) {
  return page.locator('input[name="library-filter"]');
}

/**
 * Choose a Tag in the Filter library field from the keyboard. Tags load after
 * the field appears, so wait for the option before moving to it; keys pressed
 * earlier would find nothing to choose.
 */
export async function chooseLibraryTag(
  page: Page,
  search: string,
  tag: string
) {
  const library = control(page, "combobox", "filter-library");
  await library.fill(search);
  await expect(
    page.getByRole("option", { name: tag, exact: true })
  ).toBeVisible();
  await library.press("ArrowDown");
  await library.press("Enter");
  return library;
}

/** Choose what to add in the plus button's menu, in the Sidebar's toolbar or, while
 *  it is hidden, in the List View's. */
export async function addFromSidebar(
  page: Page,
  item: "add-feed" | "add-topic" | "create-folder" | "create-smart-folder"
) {
  await control(page, "button", "sidebar-add").click();
  await page.getByTestId(item).click();
}

/** Choose the filter from the native View menu, which also works without a Sidebar. */
export async function selectFilterFromMenu(
  page: Page,
  filter: CollectionFilter
) {
  await page.evaluate((value) => {
    (
      window as unknown as {
        xagaCapture: { selectCollectionFilterMenu(value: string): void };
      }
    ).xagaCapture.selectCollectionFilterMenu(value);
  }, filter);
  await expectFilter(page, filter);
}

/** Read the View menu's checked item, without opening the popup or moving focus. */
export async function expectFilter(page: Page, filter: CollectionFilter) {
  await expect
    .poll(() =>
      page.evaluate(() =>
        (
          window as unknown as {
            xagaCapture?: { getCollectionFilterMenu(): string | undefined };
          }
        ).xagaCapture?.getCollectionFilterMenu()
      )
    )
    .toBe(filter);
}

/** Choose how the open Topic is ordered, from the header's sort menu. */
export async function sortTopic(page: Page, sort: "similarity" | "timestamp") {
  await control(page, "button", "topic-sort").click();
  await control(page, "menuitemradio", `topic-sort-${sort}`).click();
}

/** Exercise the native Show Sidebar preference through the capture adapter. */
export async function setSidebarVisible(page: Page, visible: boolean) {
  await page.evaluate(async (show) => {
    const capture = (
      window as unknown as {
        xagaCapture: { setShowSidebar(value: boolean): Promise<void> };
      }
    ).xagaCapture;
    await capture.setShowSidebar(show);
  }, visible);
  await expect(page.getByTestId("sidebar-column-resize")).toHaveCount(
    visible ? 1 : 0
  );
}

export async function addArticleFavorite(page: Page) {
  await shareAction(page, "favorite-toggle");
  await control(page.getByRole("dialog"), "button", "add").click();
}

/** How much of a row's text is painted, as the sum of each pixel's distance from the
 *  background. Hiding the row's fill leaves the text as the only difference. */
export async function measureInk(page: Page, row: Locator, text: string) {
  await page.mouse.move(0, 400);
  await row.evaluate((node) => {
    node.style.setProperty("background-color", "transparent", "important");
    node.style.setProperty("transition", "none");
  });
  const image = (await row.locator(text).screenshot()).toString("base64");
  return page.evaluate(async (image) => {
    const bytes = Uint8Array.from(atob(image), (c) => c.charCodeAt(0));
    const bitmap = await createImageBitmap(new Blob([bytes]));
    const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
    const context = canvas.getContext("2d")!;
    context.drawImage(bitmap, 0, 0);
    const { data } = context.getImageData(0, 0, bitmap.width, bitmap.height);
    let ink = 0;
    for (let i = 0; i < data.length; i += 4) ink += Math.abs(data[i] - data[0]);
    return ink;
  }, image);
}
