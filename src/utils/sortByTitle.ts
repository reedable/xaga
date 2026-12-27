import { displayTitle } from "../text/displayText";

type Titled = { title: string; __kind?: string };

const names = new Intl.Collator(undefined, {
  numeric: true,
  sensitivity: "base",
});

/** Ignores case and compares numbers by value, so "Week 2" precedes "Week 10". */
export default function sortByTitle(a: Titled, b: Titled) {
  return names.compare(displayTitle(a), displayTitle(b));
}
