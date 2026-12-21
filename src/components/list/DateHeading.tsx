import css from "./EntityList.module.css";

/**
 * A pinned date heading. It is plain text in reading order, not a focus stop,
 * so keyboard navigation moves between rows only.
 */
export function DateHeading({ label }: { label: string }) {
  return <h3 className={css.DateHeading}>{label}</h3>;
}
