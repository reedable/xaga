/** Attributes for an input whose text must stay as typed, such as a search, an
 *  address, or a tag name. The system must not complete, correct, capitalize, or
 *  mark it. In a MUI field, set them on `htmlInput`: on `input`, they reach the
 *  element around the input instead. */
export const LITERAL_INPUT = {
  autoComplete: "off",
  autoCorrect: "off",
  autoCapitalize: "off",
  spellCheck: false,
} as const;
