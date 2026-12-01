//! AltPOS backend. All business logic, money math and persistence live here;
//! the React frontend only renders data and sends user intents via `invoke()`.

pub mod audit;
pub mod auth;
pub mod backups;
pub mod catalog;
pub mod clock;
pub mod commands;
pub mod data_io;
pub mod db;
pub mod error;
pub mod inventory;
pub mod legacy;
pub mod license;
pub mod money;
pub mod pricing;
pub mod printing;
pub mod purchasing;
pub mod qty;
pub mod recovery;
pub mod report_catalog;
pub mod reports;
pub mod sales;
pub mod settings;
pub mod shifts;
pub mod state;
pub mod terminals;
pub mod users;

use tauri::Manager;

use crate::state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let result = tauri::Builder::default()
        .setup(|app| {
            // %APPDATA%\AltPOS\altpos.db (roaming app data, independent of the
            // bundle identifier so a future identifier change can't move it).
            let base = app.path().data_dir()?;
            let dir = base.join(legacy::APP_DIR_NAME);
            std::fs::create_dir_all(&dir)?;
            let db_path = dir.join(db::DB_FILE_NAME);
            // First start after the BitPOS -> AltPOS rename: back up and move old data.
            let moved = legacy::migrate_from_bitpos(&base.join(legacy::LEGACY_DIR_NAME), &db_path)
                .map_err(|e| e.to_string())?;
            let conn = db::open(&db_path).map_err(|e| e.to_string())?;
            if let Some(moved) = &moved {
                audit::write(
                    &conn,
                    &audit::AuditEntry {
                        action: "app.migrated_from_bitpos",
                        entity: Some("database"),
                        after: serde_json::to_value(moved).ok(),
                        ..Default::default()
                    },
                )
                .map_err(|e| e.to_string())?;
            }
            // Marks every launch; any previous session ended with the last run.
            audit::write(
                &conn,
                &audit::AuditEntry {
                    action: "app.start",
                    after: Some(serde_json::json!({ "version": env!("CARGO_PKG_VERSION") })),
                    ..Default::default()
                },
            )
            .map_err(|e| e.to_string())?;
            app.manage(AppState::new(conn, db_path));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::system::app_info,
            commands::system::health_check,
            commands::system::get_settings,
            commands::system::update_setting,
            commands::system::license_status,
            commands::system::license_activate,
            commands::auth::auth_status,
            commands::auth::auth_bootstrap,
            commands::auth::auth_login,
            commands::auth::auth_logout,
            commands::auth::auth_approvers,
            commands::auth::auth_override,
            commands::auth::auth_recover,
            commands::auth::recovery_status,
            commands::auth::recovery_regenerate,
            commands::users::users_list,
            commands::users::users_create,
            commands::users::users_update,
            commands::users::users_reset_pin,
            commands::users::users_unlock,
            commands::users::users_change_own_pin,
            commands::catalog::catalog_meta,
            commands::catalog::categories_list,
            commands::catalog::categories_save,
            commands::catalog::categories_delete,
            commands::catalog::products_list,
            commands::catalog::products_search,
            commands::catalog::products_lookup,
            commands::catalog::products_by_ids,
            commands::catalog::products_save,
            commands::catalog::products_set_active,
            commands::catalog::catalog_seed_demo,
            commands::checkout::shift_current,
            commands::checkout::shift_summary,
            commands::checkout::shift_open,
            commands::checkout::cash_move,
            commands::checkout::shift_close,
            commands::checkout::x_reading,
            commands::checkout::checkout_quote,
            commands::checkout::cart_void_needs_approval,
            commands::checkout::cart_void_lines,
            commands::checkout::cart_authorize_discount,
            commands::checkout::cart_clear_discount,
            commands::checkout::checkout_post,
            commands::checkout::sales_recent,
            commands::checkout::sale_detail,
            commands::checkout::sale_void,
            commands::checkout::sale_refund,
            commands::checkout::held_list,
            commands::checkout::held_save,
            commands::checkout::held_take,
            commands::inventory::stock_receive,
            commands::inventory::stock_adjust,
            commands::inventory::stock_ledger,
            commands::inventory::alerts_low_stock,
            commands::inventory::alerts_expiring,
            commands::purchasing::suppliers_list,
            commands::purchasing::supplier_save,
            commands::purchasing::po_list,
            commands::purchasing::po_get,
            commands::purchasing::po_suggest_low_stock,
            commands::purchasing::po_create,
            commands::purchasing::po_update,
            commands::purchasing::po_delete,
            commands::purchasing::po_mark_ordered,
            commands::purchasing::po_receive,
            commands::purchasing::po_quick_receive,
            commands::purchasing::po_cancel,
            commands::purchasing::po_return,
            commands::data_io::import_preview,
            commands::data_io::import_commit,
            commands::data_io::import_template,
            commands::data_io::data_export,
            commands::printing::printers_list,
            commands::printing::print_receipt,
            commands::printing::receipt_preview,
            commands::printing::print_test,
            commands::printing::drawer_kick,
            commands::reports::dashboard_kpis,
            commands::reports::reports_catalog,
            commands::reports::report_run,
            commands::reports::report_export_csv,
            commands::reports::journal_export_csv,
            commands::reports::audit_export_csv,
            commands::reports::audit_verify,
            commands::backups::backup_create,
            commands::backups::backup_list,
            commands::backups::backup_restore,
        ])
        .run(tauri::generate_context!());

    if let Err(err) = result {
        eprintln!("AltPOS failed to start: {err}");
        std::process::exit(1);
    }
}
