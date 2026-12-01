import { Toaster as Sonner } from "sonner";

import { useTheme } from "@/theme/ThemeProvider";

export function Toaster() {
  const { resolved } = useTheme();
  return (
    <Sonner
      theme={resolved}
      position="bottom-right"
      richColors
      closeButton
      duration={3000}
      toastOptions={{ className: "font-sans" }}
    />
  );
}
