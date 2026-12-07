/**
 * Money formatting for the redesign: amounts are ink, with a real minus sign (−) or a plus sign
 * instead of red and green, in tabular figures (add the `tabular` class where they line up).
 */

const MINUS = "−";

type MoneyOptions = {
  /** ISO 4217 code; CAD when unknown. */
  currency?: string | null;
  /** Show cents (default: no cents). */
  cents?: boolean;
  /** "always": +12 / −12. "negative" (default): only −12. "never": 12 for either. */
  sign?: "always" | "negative" | "never";
  /** Leave out the currency symbol, for columns of amounts. */
  bare?: boolean;
};

export function formatMoney(amount: number, options: MoneyOptions = {}): string {
  const { currency, cents = false, sign = "negative", bare = false } = options;
  const digits = cents ? 2 : 0;
  const body = new Intl.NumberFormat("en-CA", {
    ...(bare ? {} : { style: "currency", currency: currency || "CAD" }),
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  }).format(Math.abs(amount));
  // Rounding to 0 shouldn't print "−$0".
  const rounded = Number(Math.abs(amount).toFixed(digits));
  if (rounded === 0 || sign === "never") return body;
  if (amount < 0) return `${MINUS}${body}`;
  return sign === "always" ? `+${body}` : body;
}

/** A transaction amount as listed: −84.12 for money out, +2,240.00 for money in. */
export function formatFlowAmount(amount: number, flow: "income" | "expense", currency?: string | null): string {
  const value = flow === "income" ? Math.abs(amount) : -Math.abs(amount);
  return formatMoney(value, { currency, cents: true, sign: "always", bare: !currency || currency === "CAD" });
}

export function formatPercent(ratio: number): string {
  return `${Math.round(ratio * 100)}%`;
}
