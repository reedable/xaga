import { ERROR_CODE, type ErrorCode } from "./generated/names";

// The error codes the rust layer returns from commands:
//   ERROR_CODE ↔ DomainError (crates/xaga-core/src/error.rs)
//              + AppError    (src-tauri/src/error.rs)
// A rejected command rejects with a serialized `AppError`:
//   { code: ErrorCode; message: string; detail: string }
// `message` is the only user-safe field; `detail` is the full technical text,
// for the console/log only — never render it to a user.
// The list is generated from the rust enums by `npm run types:generate`.
export { ERROR_CODE, type ErrorCode };

/** The serialized shape a rejected command rejects with. */
export interface AppError {
  diagnosticId?: string;
  code: ErrorCode;
  /** User-safe; the only field to show a user. */
  message: string;
  /** Full technical text — console/log only, never rendered to a user. */
  detail: string;
}

const CODES = new Set<string>(ERROR_CODE);

/** Narrows an unknown rejection value to a serialized `AppError`. */
export function isAppError(e: unknown): e is AppError {
  return (
    typeof e === "object" &&
    e !== null &&
    typeof (e as { code?: unknown }).code === "string" &&
    CODES.has((e as { code: string }).code)
  );
}

/** The error's code, or `undefined` if it isn't a recognized `AppError`. */
export function errorCode(e: unknown): ErrorCode | undefined {
  return isAppError(e) ? e.code : undefined;
}

/**
 * A user-safe message for any rejection value. Prefers the `AppError.message`;
 * falls back to a generic sentence rather than leaking a raw string/object.
 */
export function errorMessage(e: unknown): string {
  if (isAppError(e)) return e.message;
  return "Something went wrong.";
}
