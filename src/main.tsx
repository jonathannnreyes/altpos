import "@fontsource-variable/inter";
import "@fontsource-variable/newsreader";
import "./styles/globals.css";
import "./i18n";

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { RouterProvider } from "react-router-dom";

import { AuthGate } from "./app/AuthGate";
import { AuthProvider } from "./app/AuthProvider";
import { ErrorBoundary } from "./app/ErrorBoundary";
import { LicenseProvider } from "./app/LicenseProvider";
import { ManagerOverrideProvider } from "./app/ManagerOverride";
import { PageMetaProvider } from "./app/PageMeta";
import { router } from "./app/router";
import { SettingsProvider } from "./app/SettingsProvider";
import { Toaster } from "./components/ui/toaster";
import { TooltipProvider } from "./components/ui/tooltip";
import { applyBrand, cachedBrand } from "./theme/brands";
import { applyInitialTheme } from "./theme/initial";
import { ThemeProvider } from "./theme/ThemeProvider";

// Apply cached theme + brand before first paint to avoid a flash.
applyInitialTheme();
applyBrand(cachedBrand());

const root = document.getElementById("root");
if (!root) throw new Error("#root element missing");

createRoot(root).render(
  <StrictMode>
    <ErrorBoundary>
      <ThemeProvider>
        <SettingsProvider>
          <AuthProvider>
            <TooltipProvider delayDuration={400}>
              <AuthGate>
                <LicenseProvider>
                  <ManagerOverrideProvider>
                    <PageMetaProvider>
                      <RouterProvider router={router} />
                    </PageMetaProvider>
                  </ManagerOverrideProvider>
                </LicenseProvider>
              </AuthGate>
              <Toaster />
            </TooltipProvider>
          </AuthProvider>
        </SettingsProvider>
      </ThemeProvider>
    </ErrorBoundary>
  </StrictMode>,
);
