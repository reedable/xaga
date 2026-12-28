import { expect, it } from "vitest";
import { nameMatches, sortCollections } from "../../utils/collectionCounts";
import samples from "./generated/samples.json";
import { FeedRefreshOutcomeSchema, FeedSchema } from "./payloads";

const feed = (title: string) =>
  FeedSchema.parse({ ...samples.feed[0], title, summary: null });

it("sorts and finds Feeds by the name the user sees", () => {
  const feeds = [feed("Zebra"), feed("&quot;Quoted&quot;"), feed("&lt;b&gt;")];
  // Saved forms would sort "&lt;b&gt;" before "&quot;Quoted&quot;".
  expect(sortCollections(feeds, null).map(({ title }) => title)).toEqual([
    '"Quoted"',
    "<b>",
    "Zebra",
  ]);
  expect(nameMatches(feeds[2].title, "<b>")).toBe(true);
  expect(nameMatches(feeds[2].title, "&lt;")).toBe(false);
});

it("sanitizes the name of a Feed that could not refresh", () => {
  const [failure] = FeedRefreshOutcomeSchema.parse({
    feeds: [],
    failures: [
      {
        id: "feed",
        code: "library:read-only",
        message: "Refused",
        title: "News &lt;local&gt;<script>steal()</script>",
      },
    ],
  }).failures;
  expect(failure.title).toBe("News <local>");
});
