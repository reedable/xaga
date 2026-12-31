import css from "./EntityList.module.css";

/** Keeps the first row's fill off the header in a list without date headings. */
export function FirstRowSpace() {
  return <div className={css.FirstRowSpace} />;
}
