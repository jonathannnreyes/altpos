import {
  ChartColumn,
  CircleHelp,
  Clock,
  Package,
  Settings,
  ShoppingBag,
  ShoppingCart,
  Users,
  Warehouse,
} from "lucide-react";
import type { LucideIcon } from "lucide-react";

import type { Role } from "@/lib/api";

export interface NavItem {
  path: string;
  labelKey: string;
  icon: LucideIcon;
  /** Minimum role that sees this screen. */
  minRole: Role;
}

export const NAV_ITEMS: NavItem[] = [
  { path: "/checkout", labelKey: "nav.checkout", icon: ShoppingCart, minRole: "cashier" },
  { path: "/products", labelKey: "nav.products", icon: Package, minRole: "manager" },
  { path: "/inventory", labelKey: "nav.inventory", icon: Warehouse, minRole: "manager" },
  { path: "/purchases", labelKey: "nav.purchases", icon: ShoppingBag, minRole: "manager" },
  { path: "/shifts", labelKey: "nav.shifts", icon: Clock, minRole: "cashier" },
  { path: "/reports", labelKey: "nav.reports", icon: ChartColumn, minRole: "manager" },
  { path: "/users", labelKey: "nav.users", icon: Users, minRole: "manager" },
  { path: "/settings", labelKey: "nav.settings", icon: Settings, minRole: "manager" },
  { path: "/help", labelKey: "nav.help", icon: CircleHelp, minRole: "cashier" },
];
