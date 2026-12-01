import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { api, errorMessage } from "@/lib/api";
import type { CartLineInput, DiscountInput, Product, Quote } from "@/lib/api";

/** A cart line: what to sell and how much. Money comes only from Rust's quote. */
export interface CartLine {
  key: string;
  product: Product;
  qtyMilli: number;
}

const QUOTE_DEBOUNCE_MS = 40;
let keySeq = 0;
const newKey = () => `l${String(++keySeq)}`;

export function toInput(lines: CartLine[]): CartLineInput[] {
  return lines.map((l) => ({ productId: l.product.id, qtyMilli: l.qtyMilli }));
}

export function useCart() {
  const [lines, setLines] = useState<CartLine[]>([]);
  const [selected, setSelected] = useState(-1);
  const [discount, setDiscount] = useState<DiscountInput | null>(null);
  const [quote, setQuote] = useState<Quote | null>(null);
  const [quoteError, setQuoteError] = useState<string | null>(null);
  const reqId = useRef(0);

  // Re-price in Rust whenever the cart or discount changes.
  useEffect(() => {
    const id = ++reqId.current;
    if (lines.length === 0) {
      const t = window.setTimeout(() => {
        if (id !== reqId.current) return;
        setQuote(null);
        setQuoteError(null);
      }, 0);
      return () => window.clearTimeout(t);
    }
    const t = window.setTimeout(() => {
      api.checkoutQuote({ lines: toInput(lines), discount, payments: [] }).then(
        (q) => {
          if (id !== reqId.current) return;
          setQuote(q);
          setQuoteError(null);
        },
        (e: unknown) => {
          if (id !== reqId.current) return;
          setQuoteError(errorMessage(e));
        },
      );
    }, QUOTE_DEBOUNCE_MS);
    return () => window.clearTimeout(t);
  }, [lines, discount]);

  /** Add a product; per-piece items merge into an existing line. Returns the line index. */
  const add = useCallback((product: Product, qtyMilli = 1000): void => {
    setLines((prev) => {
      const i = product.isWeighted ? -1 : prev.findIndex((l) => l.product.id === product.id);
      if (i >= 0) {
        const next = prev.map((l, j) => (j === i ? { ...l, qtyMilli: l.qtyMilli + qtyMilli } : l));
        setSelected(i);
        return next;
      }
      setSelected(prev.length);
      return [...prev, { key: newKey(), product, qtyMilli }];
    });
  }, []);

  const setQty = useCallback((index: number, qtyMilli: number) => {
    setLines((prev) => prev.map((l, j) => (j === index ? { ...l, qtyMilli } : l)));
  }, []);

  const remove = useCallback((index: number) => {
    setLines((prev) => {
      const next = prev.filter((_, j) => j !== index);
      setSelected((s) => Math.min(s, next.length - 1));
      return next;
    });
  }, []);

  const reset = useCallback(() => {
    setLines([]);
    setSelected(-1);
    setDiscount(null);
    setQuote(null);
    setQuoteError(null);
  }, []);

  /** Replace the cart (recalling a held sale). */
  const load = useCallback((items: CartLineInput[], products: Product[]) => {
    const byId = new Map(products.map((p) => [p.id, p]));
    const next = items.flatMap((i) => {
      const product = byId.get(i.productId);
      return product ? [{ key: newKey(), product, qtyMilli: i.qtyMilli }] : [];
    });
    setLines(next);
    setSelected(next.length - 1);
    setDiscount(null);
  }, []);

  // Only trust a quote that matches the current lines.
  const fresh = useMemo(() => {
    if (!quote || quote.lines.length !== lines.length) return null;
    const same = quote.lines.every(
      (q, i) => q.productId === lines[i]?.product.id && q.qtyMilli === lines[i].qtyMilli,
    );
    return same ? quote : null;
  }, [quote, lines]);

  return {
    lines,
    selected,
    setSelected,
    discount,
    setDiscount,
    quote: fresh,
    staleQuote: quote,
    quoteError,
    add,
    setQty,
    remove,
    reset,
    load,
  };
}

export type Cart = ReturnType<typeof useCart>;
