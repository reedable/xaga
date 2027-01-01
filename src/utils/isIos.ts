/** Only iOS supports this property. The stylesheets use the same check. */
export const isIos =
  globalThis.CSS?.supports?.("-webkit-touch-callout", "none") ?? false;
