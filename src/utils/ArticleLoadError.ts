import { errorMessage } from "../platform/errors";
import type { ArticleDiagnosticStep } from "../types";

export default class ArticleLoadError extends Error {
  readonly diagnosticId: string;
  readonly step: ArticleDiagnosticStep;
  readonly target?: string;
  readonly operation?: string;

  constructor(
    diagnosticId: string,
    step: ArticleDiagnosticStep,
    original: unknown,
    target?: string,
    operation?: string
  ) {
    super(errorMessage(original), { cause: original });
    this.diagnosticId = diagnosticId;
    this.step = step;
    this.target = target;
    this.operation = operation;
  }
}
