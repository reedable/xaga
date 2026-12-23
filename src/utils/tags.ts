import type { Tag, TagMerge } from "../domain";

/** Attributes for an input that takes a tag name. The system must not complete,
 *  correct, capitalize, or mark what the user types. */
export const TAG_NAME_INPUT = {
  autoComplete: "off",
  autoCorrect: "off",
  autoCapitalize: "off",
  spellCheck: false,
} as const;

// Match Rust's per-character Unicode lowercase conversion for tag identity.
export function tagNameComparison(name: string) {
  return Array.from(name.trim(), (character) => character.toLowerCase()).join(
    ""
  );
}

/** The tag that a typed name chooses: the one with exactly that name, or else
 *  the only one that contains it. */
export function tagChosenByName(tags: Tag[], name: string): Tag | undefined {
  const comparison = tagNameComparison(name);
  if (!comparison) return undefined;
  const matches = tags.filter((tag) =>
    tagNameComparison(tag.title).includes(comparison)
  );
  return (
    matches.find((tag) => tagNameComparison(tag.title) === comparison) ??
    (matches.length === 1 ? matches[0] : undefined)
  );
}

/** What `text` has before the words at its end that `tag` contains, or
 *  undefined if the tag does not contain its last word. As many words as
 *  possible belong to the tag, because a tag name can have spaces. */
export function textBeforeTag(text: string, tag: Tag): string | undefined {
  const title = tagNameComparison(tag.title);
  for (const { index } of text.matchAll(/\S+/g))
    if (title.includes(tagNameComparison(text.slice(index))))
      return text.slice(0, index);
  return undefined;
}

// Retained committed mappings carry history selections through successive merges.
export function resolveMergedTagIds(ids: Iterable<string>, merges: TagMerge[]) {
  const redirects = new Map<string, string>();
  for (const merge of merges) {
    for (const id of [merge.sourceId, merge.destinationId]) {
      if (id !== merge.survivorId) redirects.set(id, merge.survivorId);
    }
  }
  return [
    ...new Set(
      [...ids].map((id) => {
        const seen = new Set<string>();
        while (redirects.has(id) && !seen.has(id)) {
          seen.add(id);
          id = redirects.get(id)!;
        }
        return id;
      })
    ),
  ];
}

/** The definition a Tag shortcut resolves to; a merge in progress resolves to its survivor. */
export function findPinnedTag(
  id: string,
  tags: Tag[],
  merging: TagMerge[] = []
): Tag | undefined {
  const merge = merging.find(
    (item) => item.sourceId === id || item.destinationId === id
  );
  const resolved = merge?.survivorId ?? id;
  return tags.find((tag) => tag.id === resolved);
}

export function retainTagMerges(current: TagMerge[], incoming: TagMerge[]) {
  const losingId = (merge: TagMerge) =>
    merge.sourceId === merge.survivorId ? merge.destinationId : merge.sourceId;
  const merges = new Map(current.map((merge) => [losingId(merge), merge]));
  for (const merge of incoming) merges.set(losingId(merge), merge);
  return [...merges.values()];
}

export type TagGroup = { key: string; tags: Tag[] };

/** The groups that no single character makes. */
const GROUP_LABELS: Record<string, string> = { digits: "0–9", others: "A–Z" };

/** What the tags in a group start with, to show above them. */
export function tagGroupLabel(group: TagGroup): string {
  return GROUP_LABELS[group.key] ?? group.key;
}

const compareNames = (a: string, b: string) => a.localeCompare(b);

// Returns a new list of the tags sorted by name with `localeCompare`. The input
// order, which is the registry's saved order, is unchanged.
export function sortTagsByName(tags: Tag[]): Tag[] {
  return [...tags].sort((a, b) => compareNames(a.title, b.title));
}

// Groups tags for the Inspector in this order: one group per first character
// that is a symbol (neither a letter nor a Unicode decimal digit), then one
// group of tags starting with a decimal digit, then one group of all other tags.
// A character is a Unicode code point, lowercased as tag identity is. Names are
// not normalized. Symbol groups follow the order of `sortTagsByName` on their
// keys, and the tags within every group keep the order of `sortTagsByName`.
export function groupTagsByFirstCharacter(tags: Tag[]): TagGroup[] {
  const symbols = new Map<string, Tag[]>();
  const digits: Tag[] = [];
  const others: Tag[] = [];
  for (const tag of sortTagsByName(tags)) {
    const codePoint = tag.title.codePointAt(0);
    const first =
      codePoint === undefined ? "" : String.fromCodePoint(codePoint);
    if (/^\p{Nd}/u.test(first)) digits.push(tag);
    else if (/^\p{L}/u.test(first)) others.push(tag);
    else {
      const key = first.toLowerCase();
      const group = symbols.get(key);
      if (group) group.push(tag);
      else symbols.set(key, [tag]);
    }
  }
  return [
    ...[...symbols.keys()]
      .sort(compareNames)
      .map((key) => ({ key, tags: symbols.get(key)! })),
    ...(digits.length ? [{ key: "digits", tags: digits }] : []),
    ...(others.length ? [{ key: "others", tags: others }] : []),
  ];
}
