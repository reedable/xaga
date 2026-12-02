import { test, expect, startCapture } from "./fixtures";

test("capture startup can outlast a behavior assertion while waiting for actual readiness", async ({
  page,
}) => {
  let release!: () => void;
  let requested!: () => void;
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  const bootstrapRequested = new Promise<void>((resolve) => {
    requested = resolve;
  });
  await page.route(
    "**/src/platform/capture/MockPlatform.ts*",
    async (route) => {
      requested();
      await held;
      await route.continue();
    }
  );
  // Capture the rejection immediately so the previous short startup assertion
  // fails this test through its result, rather than an unhandled rejection.
  const startup = startCapture(page).then(
    () => ({ ready: true as const }),
    (error: unknown) => ({ ready: false as const, error })
  );
  try {
    await bootstrapRequested;
    // Intentionally keep bootstrap blocked through the ordinary assertion's
    // deadline. This supplies the delayed-startup stimulus without a fixed sleep.
    await expect(
      expect(page.locator("html")).toHaveAttribute("data-capture-ready", "true")
    ).rejects.toThrow();
  } finally {
    release();
  }
  expect(await startup).toEqual({ ready: true });
});
