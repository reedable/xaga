import type { Platform } from "../platform/Platform";
import { errorCode } from "../platform/errors";
import {
  isAbortError,
  type ArticleDiagnosticOutcome,
  type ArticleDiagnosticStep,
} from "../types";
import ArticleLoadError from "./ArticleLoadError";

/** A single frontend operation, with native events joined by the same ID.
 * Diagnostic transport failures must never prevent reading an article.
 */
export default class ArticleLoadAttempt {
  private pending: Promise<void> = Promise.resolve();
  private readonly platform: Platform;
  readonly id: string;
  private readonly signal?: AbortSignal;
  private target?: string;
  private operation?: string;

  private constructor(platform: Platform, id: string, signal?: AbortSignal) {
    this.platform = platform;
    this.id = id;
    this.signal = signal;
  }

  static async create(
    platform: Platform,
    mode: string,
    signal?: AbortSignal,
    target?: string
  ) {
    const id = await platform.createArticleDiagnostic(mode).catch(() => "");
    const attempt = new ArticleLoadAttempt(platform, id, signal);
    attempt.target = target;
    attempt.operation = mode;
    return attempt;
  }

  static localHistory(platform: Platform, signal?: AbortSignal) {
    return new ArticleLoadAttempt(platform, "", signal);
  }

  addEvent(
    step: ArticleDiagnosticStep,
    outcome: ArticleDiagnosticOutcome,
    code = ""
  ) {
    if (!this.id) return;
    this.pending = this.pending
      .then(() =>
        this.platform.addArticleDiagnosticEvent(this.id, step, outcome, code)
      )
      .catch(() => {});
  }

  async runStep<T>(
    step: ArticleDiagnosticStep,
    fn: () => T | Promise<T>
  ): Promise<T> {
    this.addEvent(step, "started");
    try {
      if (this.signal?.aborted)
        throw new DOMException("Cancelled", "AbortError");
      await this.pending;
      if (this.signal?.aborted)
        throw new DOMException("Cancelled", "AbortError");
      const value = await fn();
      if (this.signal?.aborted)
        throw new DOMException("Cancelled", "AbortError");
      this.addEvent(step, "succeeded");
      return value;
    } catch (error) {
      if (error instanceof ArticleLoadError) throw error;
      const cancelled = isAbortError(error);
      const failedStep =
        errorCode(error) === "article:processing" ? "extract" : step;
      this.addEvent(
        failedStep,
        cancelled ? "cancelled" : "failed",
        getErrorCode(error)
      );
      if (cancelled) throw error;
      throw new ArticleLoadError(
        this.id,
        failedStep,
        error,
        this.target,
        this.operation
      );
    }
  }

  async complete(outcome: ArticleDiagnosticOutcome = "succeeded") {
    this.addEvent("attempt", outcome);
    await this.pending;
  }
}

function getErrorCode(error: unknown): string {
  if (isAbortError(error)) return "AbortError";

  const code = errorCode(error);
  if (code) return code;

  // Exception messages may quote article content. Include only standard names.
  if (
    error instanceof Error &&
    ["TypeError", "RangeError", "SyntaxError"].includes(error.name)
  ) {
    return error.name;
  }
  return "article:unknown";
}
