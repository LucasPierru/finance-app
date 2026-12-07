const ACRONYMS = new Set(["tfsa", "rrsp", "resp", "rrif", "fhsa", "lira", "hsa", "ira", "cd"]);

/** Plaid's account subtype or type as a label: "TFSA", "Credit card", "Checking". */
export function accountKind(kind: string): string {
  return kind
    .split(" ")
    .map((word, i) => (ACRONYMS.has(word.toLowerCase()) ? word.toUpperCase() : i === 0 ? word[0].toUpperCase() + word.slice(1) : word))
    .join(" ");
}
