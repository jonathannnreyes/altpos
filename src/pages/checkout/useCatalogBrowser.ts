import { useEffect, useState } from "react";

import { api, errorMessage } from "@/lib/api";
import type { Category, Product } from "@/lib/api";

const DEBOUNCE_MS = 150;

/** Active categories + a debounced product search for the checkout grid. */
export function useCatalogBrowser(query: string, categoryId: number | null) {
  const [categories, setCategories] = useState<Category[]>([]);
  const [products, setProducts] = useState<Product[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    api.categoriesList().then(
      (c) => {
        if (!cancelled) setCategories(c.filter((x) => x.productCount > 0));
      },
      () => undefined,
    );
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    const timer = window.setTimeout(() => {
      api.productsSearch(query, categoryId).then(
        (p) => {
          if (cancelled) return;
          setProducts(p);
          setError(null);
        },
        (e: unknown) => {
          if (!cancelled) setError(errorMessage(e));
        },
      );
    }, DEBOUNCE_MS);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [query, categoryId]);

  return { categories, products, error };
}
