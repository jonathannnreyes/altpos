/**
 * Typed wrappers around Tauri `invoke()`. Every backend call goes through here
 * so command names and payload shapes live in one place.
 */
import { invoke } from "@tauri-apps/api/core";

export type ErrorCode =
  | "DB"
  | "IO"
  | "VALIDATION"
  | "NOT_FOUND"
  | "FORBIDDEN"
  | "INTERNAL"
  | "AUTH"
  | "LOCKED"
  | "UNAUTHENTICATED"
  | "UNLICENSED";

/** User-facing message for any thrown value. */
export function errorMessage(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

export class AppError extends Error {
  readonly code: ErrorCode;
  constructor(code: ErrorCode, message: string) {
    super(message);
    this.name = "AppError";
    this.code = code;
  }
}

function isBackendError(e: unknown): e is { code: ErrorCode; message: string } {
  return typeof e === "object" && e !== null && "code" in e && "message" in e;
}

let onUnauthenticated: (() => void) | null = null;

let onUnlicensed: (() => void) | null = null;

/** Called whenever the backend refuses an action because AltPOS is read-only. */
export function setUnlicensedHandler(fn: (() => void) | null): void {
  onUnlicensed = fn;
}

/** Called whenever the backend reports there is no signed-in session. */
export function setUnauthenticatedHandler(fn: (() => void) | null): void {
  onUnauthenticated = fn;
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    if (isBackendError(e)) {
      if (e.code === "UNAUTHENTICATED") onUnauthenticated?.();
      if (e.code === "UNLICENSED") onUnlicensed?.();
      throw new AppError(e.code, e.message);
    }
    throw new AppError("INTERNAL", typeof e === "string" ? e : String(e));
  }
}

// ---------------------------------------------------------------- system
export type LicenseState =
  "licensed" | "trial" | "expired" | "trialOver" | "wrongMachine" | "invalid";

export interface LicenseStatus {
  state: LicenseState;
  /** No selling, shifts or stock/catalogue changes. */
  readOnly: boolean;
  /** This PC's Machine ID, sent to the AltPOS supplier for a key. */
  machineId: string;
  customer: string | null;
  licenseNo: number | null;
  /** YYYY-MM-DD; null for lifetime licenses and trials. */
  expiresOn: string | null;
  /** Days left in the trial or before the license ends (0 = last day). */
  daysLeft: number | null;
  trialEndsOn: string | null;
}

export interface AppInfo {
  name: string;
  version: string;
  dbPath: string;
  schemaVersion: number;
  sqliteVersion: string;
  journalMode: string;
}

export interface HealthReport {
  dbOk: boolean;
  integrity: string;
  auditChain: { entries: number; ok: boolean; firstBadId: number | null };
  inventory: {
    ok: boolean;
    productMismatches: {
      productId: number;
      productName: string;
      onHandMilli: number;
      ledgerMilli: number;
    }[];
    batchMismatches: {
      batchId: number;
      productId: number;
      productName: string;
      remainingMilli: number;
      ledgerMilli: number;
    }[];
  };
}

export type Settings = Record<string, string>;

// ---------------------------------------------------------------- auth & users
export type Role = "cashier" | "manager" | "owner";

export const ROLE_RANK: Record<Role, number> = { cashier: 10, manager: 20, owner: 30 };
export const hasRole = (user: { role: Role } | null, min: Role): boolean =>
  user !== null && ROLE_RANK[user.role] >= ROLE_RANK[min];

export interface SessionUser {
  id: number;
  username: string;
  fullName: string;
  role: Role;
}

export interface UserSummary extends SessionUser {
  isActive: boolean;
  isLocked: boolean;
  lastLoginAt: string | null;
  createdAt: string;
}

export interface AuthStatus {
  needsSetup: boolean;
  user: SessionUser | null;
  users: UserSummary[];
}

export interface OverrideGrant {
  token: string;
  approverId: number;
  approverName: string;
  action: string;
  expiresAt: string;
}

export interface RecoveryResult {
  user: SessionUser;
  /** Plaintext recovery code: shown once, never stored by the UI. */
  recoveryCode: string;
}

export interface RecoveryStatus {
  active: boolean;
  createdAt: string | null;
}

export interface NewUser {
  fullName: string;
  username: string;
  role: Role;
  pin: string;
}

export interface UserPatch {
  fullName: string;
  role: Role;
  isActive: boolean;
}

// ---------------------------------------------------------------- catalog
export type VatType = "VAT" | "EXEMPT" | "ZERO";
/** NONE: not eligible; FULL: VAT removed + 20%; BASIC: basic-necessities special %. */
export type ScPwdType = "NONE" | "FULL" | "BASIC";

export interface CatalogMeta {
  units: string[];
  measureUnits: string[];
  categoryColors: string[];
}

export interface Category {
  id: number;
  name: string;
  color: string | null;
  sortOrder: number;
  isActive: boolean;
  productCount: number;
}

export interface CategoryInput {
  name: string;
  color: string | null;
  sortOrder: number;
  isActive: boolean;
}

export interface Product {
  id: number;
  sku: string;
  barcode: string | null;
  name: string;
  categoryId: number | null;
  categoryName: string | null;
  categoryColor: string | null;
  unit: string;
  priceCentavos: number;
  costCentavos: number;
  /** Computed in Rust; basis points (1529 = 15.29%). */
  marginBp: number | null;
  vatType: VatType;
  scPwdType: ScPwdType;
  isWeighted: boolean;
  trackStock: boolean;
  stockQtyMilli: number;
  reorderLevelMilli: number;
  isLowStock: boolean;
  isActive: boolean;
  updatedAt: string;
}

/** Amounts and quantities are sent as typed; Rust parses and validates them. */
export interface ProductInput {
  sku: string | null;
  barcode: string | null;
  name: string;
  categoryId: number | null;
  unit: string;
  price: string;
  cost: string;
  vatType: VatType;
  scPwdType: ScPwdType;
  isWeighted: boolean;
  trackStock: boolean;
  reorderLevel: string;
  isActive: boolean;
}

export interface StockMutation {
  productId: number;
  productName: string;
  previousQuantityMilli: number;
  newQuantityMilli: number;
  deltaMilli: number;
}

export interface StockLedgerEntry {
  id: number;
  productId: number;
  productName: string;
  sku: string;
  batchId: number | null;
  lotNo: string | null;
  expiryDate: string | null;
  kind: "OPENING" | "IN" | "SALE" | "VOID" | "REFUND" | "ADJUST";
  quantityDeltaMilli: number;
  unitCostCentavos: number;
  reason: string | null;
  referenceType: string | null;
  referenceId: number | null;
  userName: string | null;
  createdAt: string;
}

export interface LowStockAlert {
  productId: number;
  name: string;
  sku: string;
  unit: string;
  quantityMilli: number;
  reorderLevelMilli: number;
  isActive: boolean;
}

export interface ExpiringAlert {
  batchId: number;
  productId: number;
  productName: string;
  sku: string;
  lotNo: string | null;
  expiryDate: string;
  quantityMilli: number;
  daysToExpiry: number;
}

export interface PrinterInfo {
  name: string;
  isDefault: boolean;
}

/** Exact text the next print of a sale would produce (rendered in Rust). */
export interface ReceiptPreview {
  docNo: string;
  /** Characters per line: 32 for 58 mm, 48 for 80 mm. */
  width: number;
  paperWidthMm: number;
  /** The next print will be marked REPRINT. */
  reprint: boolean;
  text: string;
}

export interface SeedReport {
  categories: number;
  products: number;
}

// ---------------------------------------------------------------- purchasing
export interface SupplierInput {
  name: string;
  contactPerson: string | null;
  phone: string | null;
  email: string | null;
  address: string | null;
  tin: string | null;
  terms: string | null;
  notes: string | null;
  isActive: boolean;
}

export interface Supplier extends SupplierInput {
  id: number;
  /** Purchase orders still waiting for delivery. */
  openOrders: number;
}

export type PoStatus = "draft" | "ordered" | "partial" | "received" | "cancelled";

export interface PoLineInput {
  productId: number;
  /** Quantity as typed, e.g. "24". */
  quantity: string;
  /** Blank = the product's current cost. */
  unitCost: string | null;
  /** Quick receive only. */
  lotNo?: string | null;
  expiryDate?: string | null;
}

export interface PoInput {
  supplierId: number;
  orderDate: string | null;
  expectedDate: string | null;
  notes: string | null;
  lines: PoLineInput[];
}

export interface PoSummary {
  id: number;
  poNo: string;
  supplierId: number;
  supplierName: string;
  status: PoStatus;
  orderDate: string | null;
  expectedDate: string | null;
  lineCount: number;
  orderedCentavos: number;
  receivedCentavos: number;
  createdAt: string;
  updatedAt: string;
}

export interface PoLine {
  id: number;
  lineNo: number;
  productId: number;
  sku: string;
  barcode: string | null;
  name: string;
  unit: string;
  isWeighted: boolean;
  qtyOrderedMilli: number;
  qtyReceivedMilli: number;
  qtyCancelledMilli: number;
  qtyReturnedMilli: number;
  qtyOutstandingMilli: number;
  unitCostCentavos: number;
  lineTotalCentavos: number;
}

export interface ReceiptLine {
  id: number;
  poLineId: number;
  productId: number;
  name: string;
  unit: string;
  qtyMilli: number;
  unitCostCentavos: number;
  lotNo: string | null;
  expiryDate: string | null;
  qtyReturnedMilli: number;
  qtyReturnableMilli: number;
}

export interface Receipt {
  id: number;
  grNo: string;
  supplierDocNo: string | null;
  notes: string | null;
  receivedAt: string;
  userName: string;
  totalCentavos: number;
  lines: ReceiptLine[];
}

export interface SupplierReturn {
  id: number;
  rsNo: string;
  reason: string;
  createdAt: string;
  userName: string;
  totalCentavos: number;
  lines: {
    grLineId: number;
    productId: number;
    name: string;
    unit: string;
    qtyMilli: number;
    unitCostCentavos: number;
  }[];
}

export interface PurchaseOrder {
  id: number;
  poNo: string;
  supplierId: number;
  supplierName: string;
  status: PoStatus;
  orderDate: string | null;
  expectedDate: string | null;
  notes: string | null;
  createdBy: string;
  createdAt: string;
  orderedBy: string | null;
  orderedAt: string | null;
  closedAt: string | null;
  cancelledBy: string | null;
  cancelReason: string | null;
  orderedCentavos: number;
  receivedCentavos: number;
  returnedCentavos: number;
  lines: PoLine[];
  receipts: Receipt[];
  returns: SupplierReturn[];
}

export interface ReceiveLineInput {
  poLineId: number;
  quantity: string;
  unitCost: string | null;
  lotNo: string | null;
  expiryDate: string | null;
}

export interface ReceiveInput {
  supplierDocNo: string | null;
  notes: string | null;
  lines: ReceiveLineInput[];
}

export interface ReturnInput {
  reason: string;
  lines: { grLineId: number; quantity: string }[];
}

export interface SuggestedLine {
  productId: number;
  sku: string;
  barcode: string | null;
  name: string;
  unit: string;
  isWeighted: boolean;
  onHandMilli: number;
  reorderLevelMilli: number;
  qtyMilli: number;
  unitCostCentavos: number;
}

// ---------------------------------------------------------------- import / export
export type ImportKind = "products" | "suppliers";
export type FileFormat = "xlsx" | "csv";
export type ImportAction = "create" | "update" | "unchanged" | "error";

export interface ImportRow {
  /** Row number as shown in Excel (header = 1). */
  rowNo: number;
  action: ImportAction;
  label: string;
  messages: string[];
  changes: string[];
}

export interface ImportResult {
  kind: ImportKind;
  fileName: string;
  committed: boolean;
  created: number;
  updated: number;
  unchanged: number;
  errors: number;
  ignoredColumns: string[];
  rows: ImportRow[];
}

export interface ExportFile {
  fileName: string;
  mime: string;
  bytes: number[];
}

// ---------------------------------------------------------------- checkout
export interface Shift {
  id: number;
  userId: number;
  userName: string;
  openedAt: string;
  openingCashCentavos: number;
}

export interface ShiftSummary {
  shift: Shift;
  expectedCashCentavos: number;
  grossCentavos: number;
  discountsCentavos: number;
  seniorDiscountCentavos: number;
  pwdDiscountCentavos: number;
  otherDiscountCentavos: number;
  netSalesCentavos: number;
  vatableCentavos: number;
  vatCentavos: number;
  vatExemptCentavos: number;
  zeroRatedCentavos: number;
  cashSalesCentavos: number;
  cashReversalsCentavos: number;
  cashInCentavos: number;
  cashOutCentavos: number;
  nonCashCentavos: number;
  saleCount: number;
  voidCount: number;
  voidCentavos: number;
  refundCount: number;
  refundCentavos: number;
  firstDocument: string | null;
  lastDocument: string | null;
  paymentTotals: { method: string; amountCentavos: number }[];
}

export interface DashboardKpis {
  salesToday: number;
  transactionsToday: number;
  averageSaleToday: number;
  lowStockCount: number;
  expiringCount: number;
}
export interface BackupInfo {
  name: string;
  bytes: number;
  modified: string;
}
export type ReportCategory = "sales" | "profit" | "tax" | "inventory" | "purchasing" | "cash";
export type ReportColumnKind = "text" | "money" | "qty" | "int" | "percent" | "dateTime";
export interface ReportDef {
  id: string;
  category: ReportCategory;
  title: string;
  description: string;
  /** False for "as of now" reports; the date range is ignored. */
  usesDates: boolean;
}
export interface ReportColumn {
  key: string;
  label: string;
  kind: ReportColumnKind;
}
/** Money in centavos, qty in milli-units, percent in basis points, times as UTC ISO. */
export type ReportCell = number | string | null;
export interface ReportTable extends ReportDef {
  from: string;
  to: string;
  asOf: string;
  columns: ReportColumn[];
  rows: ReportCell[][];
  totals: ReportCell[] | null;
  notes: string[];
}

export interface CartLineInput {
  productId: number;
  qtyMilli: number;
}

export interface ScPwdCustomer {
  customerName: string;
  idNo: string;
  tin: string | null;
  bookletConfirmed: boolean;
}

export type DiscountInput =
  | ({ kind: "SENIOR" } & ScPwdCustomer)
  | ({ kind: "PWD" } & ScPwdCustomer)
  | { kind: "PERCENT"; rate: string }
  | { kind: "AMOUNT"; amount: string };

export type PayMethod = "CASH" | "GCASH" | "MAYA";

export interface PaymentInput {
  method: PayMethod;
  tendered?: string | null;
  amount?: string | null;
  reference?: string | null;
}

export interface CheckoutInput {
  lines: CartLineInput[];
  discount: DiscountInput | null;
  payments: PaymentInput[];
}

export type LineDiscountKind = "SC_PWD_FULL" | "SC_PWD_BASIC" | "PERCENT" | "AMOUNT";

export interface PricedLine {
  productId: number;
  name: string;
  unit: string;
  qtyMilli: number;
  unitPrice: number;
  vatType: VatType;
  gross: number;
  discount: number;
  discountKind: LineDiscountKind | null;
  vatExemption: number;
  vatable: number;
  vat: number;
  vatExempt: number;
  zeroRated: number;
  net: number;
}

export interface Totals {
  gross: number;
  discount: number;
  vatExemption: number;
  vatable: number;
  vat: number;
  vatExempt: number;
  zeroRated: number;
  total: number;
  scDiscount: number;
  pwdDiscount: number;
  otherDiscount: number;
  lineCount: number;
}

export interface Quote {
  lines: PricedLine[];
  totals: Totals;
  notices: string[];
  stockWarnings: {
    productId: number;
    name: string;
    availableMilli: number;
    requestedMilli: number;
    expiredMilli: number;
  }[];
  payment: { ok: boolean; change: number; message: string | null } | null;
}

export interface PaymentRow {
  method: PayMethod;
  amount: number;
  tendered: number;
  change: number;
  reference: string | null;
}

export interface PostedSale {
  saleId: number;
  docNo: string;
  postedAt: string;
  totals: Totals;
  payments: PaymentRow[];
  change: number;
  drawerKickError: string | null;
}

export interface SaleSummary {
  id: number;
  docNo: string;
  kind: "SALE" | "VOID" | "REFUND";
  postedAt: string;
  total: number;
  cashier: string;
  methods: string;
  voidedByDocNo: string | null;
  refundedByDocNo: string | null;
  refDocNo: string | null;
  lineCount: number;
  /** Names of the first few items, comma-separated. */
  itemsPreview: string;
  currentShift: boolean;
}

export interface DocLink {
  id: number;
  docNo: string;
}

/** Stored totals in centavos; negative for voids and refunds. */
export interface SaleTotals {
  gross: number;
  discount: number;
  vatExemption: number;
  vatable: number;
  vat: number;
  vatExempt: number;
  zeroRated: number;
  total: number;
}

export interface SaleItemDetail {
  lineNo: number;
  productId: number;
  name: string;
  sku: string;
  unit: string;
  vatType: string;
  qtyMilli: number;
  unitPrice: number;
  gross: number;
  discount: number;
  vatExemption: number;
  net: number;
  discountKind: string | null;
}

export interface PaymentDetail {
  method: string;
  amount: number;
  tendered: number;
  change: number;
  reference: string | null;
}

export interface DiscountDetail {
  kind: "SENIOR" | "PWD" | "PERCENT" | "AMOUNT";
  rateBp: number | null;
  amount: number;
  customerName: string | null;
  customerIdNo: string | null;
  customerTin: string | null;
  approvedBy: string | null;
}

export interface SaleHistoryEntry {
  ts: string;
  action: string;
  docNo: string;
  user: string | null;
  approvedBy: string | null;
  reason: string | null;
  details: unknown;
}

/** Everything recorded about one sale, void or refund (rendered from Rust). */
export interface SaleDetail {
  id: number;
  docNo: string;
  kind: SaleSummary["kind"];
  postedAt: string;
  businessDate: string;
  shiftId: number;
  currentShift: boolean;
  cashier: string;
  approvedBy: string | null;
  reason: string | null;
  customerName: string | null;
  customerTin: string | null;
  original: DocLink | null;
  voidedBy: DocLink | null;
  refundedBy: DocLink | null;
  totals: SaleTotals;
  items: SaleItemDetail[];
  payments: PaymentDetail[];
  amountPaid: number;
  tendered: number;
  change: number;
  discount: DiscountDetail | null;
  history: SaleHistoryEntry[];
}

export interface HeldCart {
  id: number;
  label: string;
  userName: string;
  createdAt: string;
  lines: CartLineInput[];
}

export const api = {
  appInfo: () => call<AppInfo>("app_info"),
  healthCheck: () => call<HealthReport>("health_check"),
  getSettings: () => call<Settings>("get_settings"),
  updateSetting: (key: string, value: string) => call<null>("update_setting", { key, value }),

  authStatus: () => call<AuthStatus>("auth_status"),
  authBootstrap: (fullName: string, username: string, pin: string) =>
    call<RecoveryResult>("auth_bootstrap", { fullName, username, pin }),
  authRecover: (ownerId: number, code: string, newPin: string) =>
    call<RecoveryResult>("auth_recover", { ownerId, code, newPin }),
  recoveryStatus: () => call<RecoveryStatus>("recovery_status"),
  recoveryRegenerate: (pin: string) => call<string>("recovery_regenerate", { pin }),
  authLogin: (userId: number, pin: string) => call<SessionUser>("auth_login", { userId, pin }),
  authLogout: (reason: "manual" | "auto_lock" = "manual") => call<null>("auth_logout", { reason }),
  authApprovers: () => call<UserSummary[]>("auth_approvers"),
  authOverride: (
    approverId: number,
    pin: string,
    action: string,
    scope: Record<string, unknown>,
    reason?: string,
  ) =>
    call<OverrideGrant>("auth_override", {
      approverId,
      pin,
      action,
      scope,
      reason: reason ?? null,
    }),

  usersList: () => call<UserSummary[]>("users_list"),
  usersCreate: (input: NewUser) => call<UserSummary>("users_create", { input }),
  usersUpdate: (id: number, patch: UserPatch) => call<UserSummary>("users_update", { id, patch }),
  usersResetPin: (id: number, pin: string) => call<null>("users_reset_pin", { id, pin }),
  usersUnlock: (id: number) => call<null>("users_unlock", { id }),
  catalogMeta: () => call<CatalogMeta>("catalog_meta"),
  categoriesList: (includeInactive = false) =>
    call<Category[]>("categories_list", { includeInactive }),
  categoriesSave: (id: number | null, input: CategoryInput) =>
    call<Category>("categories_save", { id, input }),
  categoriesDelete: (id: number) => call<null>("categories_delete", { id }),
  productsList: () => call<Product[]>("products_list"),
  productsSearch: (query: string, categoryId: number | null, limit?: number) =>
    call<Product[]>("products_search", { query, categoryId, limit: limit ?? null }),
  productsLookup: (code: string) => call<Product | null>("products_lookup", { code }),
  productsByIds: (ids: number[]) => call<Product[]>("products_by_ids", { ids }),
  productsSave: (id: number | null, input: ProductInput) =>
    call<Product>("products_save", { id, input }),
  productsSetActive: (id: number, active: boolean) =>
    call<Product>("products_set_active", { id, active }),
  catalogSeedDemo: () => call<SeedReport>("catalog_seed_demo"),

  shiftCurrent: () => call<Shift | null>("shift_current"),
  shiftSummary: () => call<ShiftSummary | null>("shift_summary"),
  shiftOpen: (openingCash: string) => call<Shift>("shift_open", { openingCash }),
  cashMove: (kind: "IN" | "OUT", amount: string, reason: string) =>
    call<null>("cash_move", { kind, amount, reason }),
  shiftClose: (countedCash: string) =>
    call<ShiftSummary>("shift_close", { countedCash, denominationsJson: null }),
  xReading: () => call<Record<string, unknown>>("x_reading"),
  dashboardKpis: () => call<DashboardKpis>("dashboard_kpis"),
  reportsCatalog: () => call<ReportDef[]>("reports_catalog"),
  reportRun: (id: string, from: string, to: string) =>
    call<ReportTable>("report_run", { id, from, to }),
  reportExportCsv: (id: string, from: string, to: string) =>
    call<string>("report_export_csv", { id, from, to }),
  journalExportCsv: (from: string, to: string) => call<string>("journal_export_csv", { from, to }),
  auditExportCsv: (from: string, to: string) => call<string>("audit_export_csv", { from, to }),
  auditVerify: () =>
    call<{ entries: number; ok: boolean; firstBadId: number | null }>("audit_verify"),
  backupCreate: () => call<BackupInfo>("backup_create"),
  backupList: () => call<BackupInfo[]>("backup_list"),
  backupRestore: (name: string) => call<null>("backup_restore", { name }),
  checkoutQuote: (input: CheckoutInput) => call<Quote>("checkout_quote", { input }),
  cartVoidNeedsApproval: () => call<boolean>("cart_void_needs_approval"),
  cartVoidLines: (lines: CartLineInput[], token: string | null, reason?: string) =>
    call<null>("cart_void_lines", { lines, token, reason: reason ?? null }),
  cartAuthorizeDiscount: (discount: DiscountInput, lines: CartLineInput[], token: string | null) =>
    call<null>("cart_authorize_discount", { discount, lines, token }),
  cartClearDiscount: () => call<null>("cart_clear_discount"),
  checkoutPost: (input: CheckoutInput) => call<PostedSale>("checkout_post", { input }),
  salesRecent: () => call<SaleSummary[]>("sales_recent"),
  saleDetail: (saleId: number) => call<SaleDetail>("sale_detail", { saleId }),
  saleVoid: (saleId: number, reason: string, token: string | null) =>
    call<{ voidId: number; voidDocNo: string; originalDocNo: string; total: number }>("sale_void", {
      saleId,
      reason,
      token,
    }),
  saleRefund: (saleId: number, reason: string, token: string | null) =>
    call<{ refundId: number; refundDocNo: string; originalDocNo: string; total: number }>(
      "sale_refund",
      { saleId, reason, token },
    ),
  heldList: () => call<HeldCart[]>("held_list"),
  heldSave: (label: string, lines: CartLineInput[]) => call<number>("held_save", { label, lines }),
  heldTake: (id: number) => call<CartLineInput[]>("held_take", { id }),

  stockReceive: (input: {
    productId: number;
    quantity: string;
    unitCost: string;
    lotNo: string | null;
    expiryDate: string | null;
  }) => call<StockMutation>("stock_receive", { input }),
  stockAdjust: (input: { productId: number; countedQuantity: string; reason: string }) =>
    call<StockMutation>("stock_adjust", { input }),
  stockLedger: (productId: number | null = null, limit = 300) =>
    call<StockLedgerEntry[]>("stock_ledger", { productId, limit }),
  alertsLowStock: () => call<LowStockAlert[]>("alerts_low_stock"),
  alertsExpiring: (daysAhead = 30) => call<ExpiringAlert[]>("alerts_expiring", { daysAhead }),
  printersList: () => call<PrinterInfo[]>("printers_list"),
  printReceipt: (saleId: number) => call<null>("print_receipt", { saleId }),
  receiptPreview: (saleId: number) => call<ReceiptPreview>("receipt_preview", { saleId }),
  licenseStatus: () => call<LicenseStatus>("license_status"),
  licenseActivate: (key: string) => call<LicenseStatus>("license_activate", { key }),
  suppliersList: (includeInactive: boolean) =>
    call<Supplier[]>("suppliers_list", { includeInactive }),
  supplierSave: (id: number | null, input: SupplierInput) =>
    call<Supplier>("supplier_save", { id, input }),
  poList: (status: PoStatus | null, supplierId: number | null, query: string | null) =>
    call<PoSummary[]>("po_list", { status, supplierId, query }),
  poGet: (id: number) => call<PurchaseOrder>("po_get", { id }),
  poSuggestLowStock: () => call<SuggestedLine[]>("po_suggest_low_stock"),
  poCreate: (input: PoInput) => call<PurchaseOrder>("po_create", { input }),
  poUpdate: (id: number, input: PoInput) => call<PurchaseOrder>("po_update", { id, input }),
  poDelete: (id: number) => call<null>("po_delete", { id }),
  poMarkOrdered: (id: number) => call<PurchaseOrder>("po_mark_ordered", { id }),
  poReceive: (id: number, input: ReceiveInput) => call<PurchaseOrder>("po_receive", { id, input }),
  poQuickReceive: (input: PoInput, supplierDocNo: string | null) =>
    call<PurchaseOrder>("po_quick_receive", { input, supplierDocNo }),
  poCancel: (id: number, reason: string) => call<PurchaseOrder>("po_cancel", { id, reason }),
  poReturn: (id: number, input: ReturnInput) => call<PurchaseOrder>("po_return", { id, input }),
  importPreview: (kind: ImportKind, fileName: string, bytes: number[]) =>
    call<ImportResult>("import_preview", { kind, fileName, bytes }),
  importCommit: (kind: ImportKind, fileName: string, bytes: number[]) =>
    call<ImportResult>("import_commit", { kind, fileName, bytes }),
  importTemplate: (kind: ImportKind, format: FileFormat) =>
    call<ExportFile>("import_template", { kind, format }),
  dataExport: (kind: ImportKind, format: FileFormat) =>
    call<ExportFile>("data_export", { kind, format }),
  printTest: () => call<null>("print_test"),
  drawerKick: () => call<null>("drawer_kick"),

  usersChangeOwnPin: (currentPin: string, newPin: string) =>
    call<null>("users_change_own_pin", { currentPin, newPin }),
};

/** True when running inside the Tauri webview (false in a plain browser tab). */
export const inTauri = (): boolean => "__TAURI_INTERNALS__" in window;
