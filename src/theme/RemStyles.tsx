import createCache from "@emotion/cache";
import { CacheProvider } from "@emotion/react";
import type { ReactNode } from "react";
import { prefixer } from "stylis";
import { fontWeightPlugin } from "./fontWeightPlugin";
import { remStylePlugin } from "./remStylePlugin";

// The conversion runs first so the prefixed copies are made from rem values.
const cache = createCache({
  key: "css",
  stylisPlugins: [remStylePlugin, fontWeightPlugin, prefixer],
});

export default function RemStyles({ children }: { children: ReactNode }) {
  return <CacheProvider value={cache}>{children}</CacheProvider>;
}
