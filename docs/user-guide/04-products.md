# 4. Products and categories

**Who:** managers and owners. Go to **Products**.

Products are what you sell. Categories group them so cashiers can browse
faster. Stock quantities are **not** edited here: they change only through
sales, deliveries and stock counts (see [Inventory](05-inventory.md)).

## Trying AltPOS with demo products

With an empty product list, the owner can press **Load demo products**. That
adds 76 sample grocery items in 12 categories, with opening stock.

- Demo barcodes start with `200` and won't match real packaging.
- Demo prices are examples only.
- Before going live, edit the demo products to match your real stock, or
  archive them and add your own.

## Adding or editing a product

Press **Add product**, or click a product to edit it.

| Field                       | What to enter                                                                                                                                                                   |
| --------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Product name**            | As it should appear on screen and on the receipt.                                                                                                                               |
| **Barcode**                 | Scan it into the field. Leave it blank for loose items. EAN-8, UPC-A, EAN-13 and GTIN-14 are checked; other codes are allowed as internal codes. Each barcode can be used once. |
| **SKU**                     | Your own product code. Leave it blank and AltPOS makes one (P00001…).                                                                                                           |
| **Category**                | Optional, but it helps browsing and category reports.                                                                                                                           |
| **Sold per**                | piece, pack, box, bottle, can, sachet, pouch, jar, bar, tray, dozen, roll, kg, g, L or mL.                                                                                      |
| **Sold by weight / volume** | Only for kg, g, L and mL. The cashier then enters a quantity such as 0.5.                                                                                                       |
| **Selling price**           | The shelf price **including VAT**.                                                                                                                                              |
| **Unit cost**               | What you pay the supplier. Used for margin and inventory-value reports.                                                                                                         |
| **VAT**                     | **VAT** (most groceries), **VAT-exempt** (e.g. rice, fresh eggs, fruit and vegetables), or **Zero-rated** (rare; ask your accountant).                                          |
| **Senior / PWD discount**   | See below.                                                                                                                                                                      |
| **Reorder level**           | The product shows as **low stock** at or below this quantity.                                                                                                                   |
| **Track stock**             | Turn it off for services or items you don't count.                                                                                                                              |

AltPOS shows the **margin** between price and cost as you type. Changes to
price and cost are recorded in the audit log, with the old and new values.

### Senior / PWD discount

- **Not eligible:** no Senior/PWD discount on this item.
- **20% + VAT-exempt:** the general rule. VAT is removed, then 20% is taken
  off.
- **Basic necessity:** basic necessities and prime commodities get the special
  grocery rate, up to the cap.

The rates and the cap are owner settings that **must be confirmed with your
accountant/BIR** before you rely on them. Which items are basic necessities
follows the current DTI/DA lists.

## Archiving

You can't delete products, because sales history needs them.

- **Archive** a product you no longer sell. It disappears from checkout; its
  history and stock records stay.
- **Restore** it any time.
- Use the status filter to see **Archived** products.

## Finding products

Search by name, SKU or barcode. You can filter by category, VAT type and status
(Active, Low stock, Archived, All).

## Categories

On the **Categories** tab you can add, rename and colour categories.

- **Sort order:** lower numbers appear first on the checkout chips.
- **Show at checkout:** turn it off to hide a category's chip.
- **Delete:** only possible when no products use the category, including
  archived ones. Otherwise, turn off **Show at checkout** instead.
