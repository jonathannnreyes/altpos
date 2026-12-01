# 12. Importing and exporting (moving from manual records)

**Who:** managers and owners.

Instead of typing every product, you can load your whole list, with the stock
you have now, from an Excel file. The same tool exports what's in AltPOS, so
you can update prices in Excel and load them back.

- **Products:** **Products → Import / export**.
- **Suppliers:** **Purchases → Suppliers → Import / export**.

## Moving from paper or Excel, step by step

1. **Do it before you start selling,** ideally after closing, when you can
   count the shelves.
2. **Download the template:** press **Import / export → Excel template**. It
   has the right columns, two example rows, drop-down lists, and an
   **Instructions** sheet that explains every column.
3. **Fill in the Products sheet,** one product per row:
   - **Name** and **Price** are required for each new product.
   - **Stock on hand** is the quantity you count now. Leave it blank for items
     you don't count (and set **Track stock** to N).
   - Use **Sold by weight = Y** for items sold by kg/g/L/mL; only those can
     have fractions like 2.5.
   - **Category** names are created automatically.
   - Delete the two example rows.
4. **Import it:** press **Import / export → Choose file…** and pick your file
   (.xlsx or .csv).
5. **Check the preview.** Nothing is saved yet. Each row shows **New**,
   **Update**, **No change** or **Problem**, with the reason.
6. **Fix any problems** in Excel (the row numbers match Excel's), save, and
   choose the file again. Import is **all or nothing**: it's only allowed when
   no row has a problem.
7. Press **Import**.
8. Check a few products, and run the **Inventory valuation** report to see the
   value of what you loaded.

Suppliers work the same way with the supplier template.

## Updating in bulk

1. **Export to Excel** your current products.
2. Change prices, costs, categories or reorder levels in Excel. Keep the SKU
   column: it's how AltPOS finds each product.
3. Import the file and check the preview: only rows you changed show
   **Update**, with each change listed (e.g. `Price: ₱45.00 → ₱47.00`).

How rows are matched and updated:

- A row with an **SKU** that exists updates that product. If the SKU is blank
  or new, a matching **Barcode** is used instead. Otherwise it's a new product.
- **Blank cells keep the current value**; they never erase anything.
- **Stock on hand** on an existing product is treated as a **stock count**: the
  difference is recorded as an adjustment whose reason is "Import:" and the
  file name, like a count on the Inventory page. Leave it blank to keep stock
  as it is.
- **Lot no** and **Expiry** apply only to the starting stock of new products.
- Suppliers are matched by **name**.

## Good to know

- Files up to 5 MB and 10,000 rows. Split bigger lists into several files.
- Keep the header row from the template. Extra columns are ignored, and the
  preview tells you which.
- In Excel, SKU and barcode columns are formatted as text so leading zeros
  stay. If you paste barcodes from elsewhere, check they didn't turn into
  numbers like `4.80001E+12`.
- CSV files from Excel ("CSV UTF-8" or plain "CSV") both work, including ñ.
- Every import and export is recorded in the audit log.
