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

export function getEntityDate(entity: ManagedEntity) {
  if (entity.effectiveAt !== undefined) {
    return stringToDate(entity.effectiveAt ?? undefined);
  }
  if (isEntry(entity)) {
    return stringToDate(entity.updatedAt, entity.publishedAt, entity.createdAt);
  }
  return stringToDate(entity.updatedAt, entity.createdAt);
}

// Use the first valid timestamp, treating Unix epoch as unset.
function stringToDate(...dateStrings: (string | undefined)[]): Date | null {
  for (const value of dateStrings) {
    if (!value) continue;
    const date = new Date(value);
    if (date.getTime()) return date;
  }
  return null;
}
