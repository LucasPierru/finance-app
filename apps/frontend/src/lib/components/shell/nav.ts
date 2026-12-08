import { ArrowLeftRight, Ellipsis, Goal, House, Landmark, LineChart, PiggyBank, Settings, TrendingUp } from "lucide-svelte";

export type NavItem = { label: string; href: string; icon: typeof House; match: (path: string) => boolean };

const under = (prefix: string) => (path: string) => path === prefix || path.startsWith(`${prefix}/`);

/** Desktop sidebar. The monthly review joins this list when it exists. */
export const sidebarItems: NavItem[] = [
  { label: "Overview", href: "/", icon: House, match: (p) => p === "/" },
  { label: "Transactions", href: "/transactions", icon: ArrowLeftRight, match: under("/transactions") },
  { label: "Budget", href: "/budget", icon: PiggyBank, match: under("/budget") },
  { label: "Goals", href: "/goals", icon: Goal, match: under("/goals") },
  { label: "Net worth", href: "/net-worth", icon: Landmark, match: under("/net-worth") },
  { label: "Projection", href: "/projection", icon: TrendingUp, match: under("/projection") },
];

export const sidebarSecondaryItems: NavItem[] = [
  { label: "Settings", href: "/settings", icon: Settings, match: under("/settings") },
];

/**
 * Phone tab bar: five tabs at most. "Budget" holds the budget and goals (see BudgetSwitch),
 * "Wealth" net worth and the projection (see WealthSwitch).
 */
export const tabItems: NavItem[] = [
  { label: "Home", href: "/", icon: House, match: (p) => p === "/" },
  { label: "Activity", href: "/transactions", icon: ArrowLeftRight, match: under("/transactions") },
  { label: "Budget", href: "/budget", icon: PiggyBank, match: (p) => under("/budget")(p) || under("/goals")(p) },
  { label: "Wealth", href: "/net-worth", icon: LineChart, match: (p) => under("/net-worth")(p) || under("/projection")(p) },
  { label: "More", href: "/settings", icon: Ellipsis, match: under("/settings") },
];
