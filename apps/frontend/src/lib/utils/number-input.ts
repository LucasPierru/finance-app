/**
 * The value of an `<input type="number">` bound with `bind:value`. Svelte turns it into a number
 * once the user types (and `null` when the field is cleared), even if it started as a string, so
 * never call string methods on it directly.
 */
export type NumberInputValue = string | number | null | undefined;

/** The field's content as trimmed text: "" when it is empty. */
export function inputText(value: NumberInputValue): string {
  return value == null ? "" : String(value).trim();
}

/** The field's number, or `null` when it is empty or not a number. */
export function inputNumber(value: NumberInputValue): number | null {
  const text = inputText(value);
  if (text === "") return null;
  const n = Number(text);
  return Number.isFinite(n) ? n : null;
}
