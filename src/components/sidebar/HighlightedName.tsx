import { useContext } from "react";
import css from "./HighlightedName.module.css";
import { NameHighlightContext } from "./NameHighlightContext";

/** The `[start, end)` ranges of `name` that match `filter`, ignoring case. */
function matchRanges(name: string, filter: string) {
  // Lower case can be longer than its source, so map each position back.
  let lower = "";
  const starts: number[] = [];
  const ends: number[] = [];
  let offset = 0;
  for (const character of name) {
    const folded = character.toLocaleLowerCase();
    for (let i = 0; i < folded.length; i += 1) {
      starts.push(offset);
      ends.push(offset + character.length);
    }
    lower += folded;
    offset += character.length;
  }
  const ranges: [number, number][] = [];
  for (
    let index = lower.indexOf(filter);
    index >= 0;
    index = lower.indexOf(filter, index + filter.length)
  )
    ranges.push([starts[index], ends[index + filter.length - 1]]);
  return ranges;
}

export default function HighlightedName({ name }: { name: string }) {
  const filter = useContext(NameHighlightContext);
  if (!filter) return name;
  const parts = [];
  let end = 0;
  for (const [from, to] of matchRanges(name, filter)) {
    parts.push(
      name.slice(end, from),
      <mark key={from} className={css.Match}>
        {name.slice(from, to)}
      </mark>
    );
    end = to;
  }
  parts.push(name.slice(end));
  return <>{parts}</>;
}
