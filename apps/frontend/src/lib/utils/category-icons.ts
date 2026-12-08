import {
  Award, Bike, Bitcoin, Briefcase, Car, CarTaxiFront, ChartLine, Clapperboard, Coffee, Coins,
  CreditCard, Dumbbell, Eye, Fuel, Gift, GraduationCap, Hammer, HeartPulse, House, KeyRound, Landmark,
  Laptop, Package, Percent, Pill, Plane, ShieldCheck, Shirt, ShoppingBag, ShoppingCart, Smartphone,
  SquareParking, Stethoscope, Tag, Ticket, TrainFront, TrendingUp, Tv, Utensils, UtensilsCrossed, Wallet,
  Wifi, Zap,
} from "lucide-svelte";

export type CategoryIcon = typeof Tag;

/**
 * Icons for the default categories and sub-categories (migrations), by name. Categories have no
 * icon in the database: a category someone creates gets its parent's icon, or a tag.
 */
const ICONS: Record<string, CategoryIcon> = {
  // Expenses
  "debt payments": CreditCard,
  education: GraduationCap,
  entertainment: Clapperboard,
  "going out": Ticket,
  "sports & fitness": Dumbbell,
  streaming: Tv,
  food: UtensilsCrossed,
  coffee: Coffee,
  "food delivery": Bike,
  groceries: ShoppingCart,
  restaurants: Utensils,
  healthcare: HeartPulse,
  "dental & vision": Eye,
  doctor: Stethoscope,
  pharmacy: Pill,
  housing: House,
  "home maintenance": Hammer,
  mortgage: Landmark,
  rent: KeyRound,
  insurance: ShieldCheck,
  shopping: ShoppingBag,
  clothing: Shirt,
  electronics: Smartphone,
  "online shopping": Package,
  transport: Car,
  flights: Plane,
  fuel: Fuel,
  parking: SquareParking,
  "public transit": TrainFront,
  rideshare: CarTaxiFront,
  utilities: Zap,
  "electricity & gas": Zap,
  "internet & phone": Wifi,
  // Income
  benefits: Gift,
  bonus: Award,
  business: Briefcase,
  dividends: Coins,
  freelance: Laptop,
  interest: Percent,
  investments: ChartLine,
  "capital gains": TrendingUp,
  crypto: Bitcoin,
  "rental income": KeyRound,
  salary: Wallet,
};

/** The icon for a category, or for a sub-category given its parent's name. */
export function categoryIcon(name: string, parentName?: string): CategoryIcon {
  return ICONS[name.trim().toLowerCase()] ?? (parentName ? ICONS[parentName.trim().toLowerCase()] : undefined) ?? Tag;
}

