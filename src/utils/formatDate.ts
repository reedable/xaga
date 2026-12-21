import { isEntry, type ManagedEntity } from "../types";

const rtf = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });

const SECOND = 1000;
export const MINUTE = 60 * SECOND;
export const HOUR = 60 * MINUTE;
export const DAY = 24 * HOUR;

export default function formatDate(entity: ManagedEntity): string {
  const date = getEntityDate(entity);
  return formatDateString(date);
}

function formatDateString(date: Date | null): string {
  if (!date) return "";
  if (isNaN(date.getTime())) return "";

  const diffMs = date.getTime() - Date.now();
  const diffM = Math.round(diffMs / MINUTE);
  if (Math.abs(diffM) < 60) return rtf.format(diffM, "minute");

  const diffH = Math.round(diffMs / HOUR);
  if (Math.abs(diffH) < 24) return rtf.format(diffH, "hour");

  const diffD = Math.round(diffMs / DAY);
  if (Math.abs(diffD) < 3) return rtf.format(diffD, "day");

  const sameYear = date.getFullYear() === new Date().getFullYear();

  return date.toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    ...(sameYear ? {} : { year: "numeric" }),
    hour: "numeric",
    minute: "2-digit",
  });
}

/**
 * The date of an entity. Rust chooses it and sends it as `effectiveAt`:
 * `effective_at` in `crates/xaga-core/src/domain.rs` is the authoritative
 * implementation of `docs/architecture/runtime/entry_timestamps.md`. The
 * fallback repeats its precedence for entities that arrive without that value,
 * such as Feeds, Topics, and browser capture fixtures; change both together.
 * An Entry's fallback date is never after `now`.
 */
export function getEntityDate(entity: ManagedEntity, now = Date.now()) {
  if (entity.effectiveAt !== undefined) {
    return stringToDate(undefined, entity.effectiveAt ?? undefined);
  }
  return stringToDate(
    isEntry(entity) ? now : undefined,
    entity.updatedAt,
    entity.publishedAt,
    entity.createdAt,
  );
}

// Use the first valid timestamp, treating Unix epoch as unset. With a `latest`
// time, a timestamp after it is not valid.
function stringToDate(
  latest: number | undefined,
  ...dateStrings: (string | undefined)[]
): Date | null {
  for (const value of dateStrings) {
    if (!value) continue;
    const date = new Date(value);
    if (!date.getTime()) continue;
    if (latest !== undefined && date.getTime() > latest) continue;
    return date;
  }
  return null;
}
