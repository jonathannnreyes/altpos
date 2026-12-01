import type { ReactNode } from "react";
import { createHashRouter, Navigate } from "react-router-dom";

import type { Role } from "@/lib/api";
import { CheckoutPage } from "@/pages/CheckoutPage";
import { HelpPage } from "@/pages/HelpPage";
import { InventoryPage } from "@/pages/InventoryPage";
import { PurchasesPage } from "@/pages/purchases/PurchasesPage";
import { ShiftsPage } from "@/pages/ShiftsPage";
import { ProductsPage } from "@/pages/products/ProductsPage";
import { ReportsPage } from "@/pages/ReportsPage";
import { SettingsPage } from "@/pages/SettingsPage";
import { UsersPage } from "@/pages/UsersPage";

import { AppShell } from "./AppShell";
import { LicensedOnly } from "./LicenseBanner";
import { RequireRole } from "./RequireRole";

const guard = (min: Role, el: ReactNode) => <RequireRole min={min}>{el}</RequireRole>;

// Hash routing: works from the bundled tauri:// origin with no server.
export const router = createHashRouter([
  {
    path: "/",
    element: <AppShell />,
    children: [
      { index: true, element: <Navigate to="/checkout" replace /> },
      {
        path: "checkout",
        element: (
          <LicensedOnly>
            <CheckoutPage />
          </LicensedOnly>
        ),
      },
      { path: "products", element: guard("manager", <ProductsPage />) },
      { path: "inventory", element: guard("manager", <InventoryPage />) },
      { path: "purchases", element: guard("manager", <PurchasesPage />) },
      {
        path: "shifts",
        element: <ShiftsPage />,
      },
      {
        path: "reports",
        element: guard("manager", <ReportsPage />),
      },
      { path: "users", element: guard("manager", <UsersPage />) },
      { path: "settings", element: guard("manager", <SettingsPage />) },
      { path: "help", element: <HelpPage /> },
      { path: "help/:chapter", element: <HelpPage /> },
      { path: "*", element: <Navigate to="/checkout" replace /> },
    ],
  },
]);
