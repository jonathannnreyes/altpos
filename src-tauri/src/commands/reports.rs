use chrono::Utc;
use tauri::State;

use crate::audit::{self, AuditEntry};
use crate::auth::Role;
use crate::clock::manila_date;
use crate::error::{AppError, AppResult};
use crate::report_catalog;
use crate::reports::{self, Kpis};
use crate::state::AppState;

#[tauri::command]
pub fn dashboard_kpis(state: State<'_, AppState>) -> AppResult<Kpis> {
    state.require(Role::Manager)?;
    let conn = state.db()?;
    reports::kpis(&conn, &manila_date(Utc::now()))
}

fn validate_range(from: &str, to: &str) -> AppResult<()> {
    let parse = |value: &str| {
        chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d")
            .ok()
            .filter(|date| date.format("%Y-%m-%d").to_string() == value)
    };
    let from_date = parse(from);
    let to_date = parse(to);
    if from_date.is_none() || to_date.is_none() || from_date > to_date {
        return Err(AppError::Validation("Enter a valid date range".into()));
    }
    Ok(())
}

/// The reports a manager can run.
#[tauri::command]
pub fn reports_catalog(
    state: State<'_, AppState>,
) -> AppResult<&'static [report_catalog::ReportDef]> {
    state.require(Role::Manager)?;
    Ok(report_catalog::CATALOG)
}

fn run_report(
    state: &State<'_, AppState>,
    id: &str,
    from: &str,
    to: &str,
) -> AppResult<report_catalog::ReportTable> {
    if report_catalog::find(id)?.uses_dates {
        validate_range(from, to)?;
    }
    let conn = state.db()?;
    report_catalog::run(&conn, id, from, to, &manila_date(Utc::now()))
}

/// Run one report for display.
#[tauri::command]
pub fn report_run(
    state: State<'_, AppState>,
    id: String,
    from: String,
    to: String,
) -> AppResult<report_catalog::ReportTable> {
    state.require(Role::Manager)?;
    run_report(&state, &id, &from, &to)
}

/// The same report as CSV for download. Each export is audited.
#[tauri::command]
pub fn report_export_csv(
    state: State<'_, AppState>,
    id: String,
    from: String,
    to: String,
) -> AppResult<String> {
    let actor = state.require(Role::Manager)?;
    let table = run_report(&state, &id, &from, &to)?;
    let conn = state.db()?;
    audit::write(
        &conn,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "report.export",
            entity: Some("report"),
            entity_id: Some(id.clone()),
            after: Some(serde_json::json!({
                "from": table.from, "to": table.to, "rows": table.rows.len()
            })),
            ..Default::default()
        },
    )?;
    Ok(report_catalog::to_csv(&table))
}

#[tauri::command]
pub fn journal_export_csv(
    state: State<'_, AppState>,
    from: String,
    to: String,
) -> AppResult<String> {
    let actor = state.require(Role::Manager)?;
    validate_range(&from, &to)?;
    let conn = state.db()?;
    let csv = reports::journal_csv(&conn, &from, &to)?;
    audit::write(
        &conn,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "journal.export",
            entity: Some("sales"),
            entity_id: Some(format!("{from}..{to}")),
            ..Default::default()
        },
    )?;
    Ok(csv)
}

#[tauri::command]
pub fn audit_export_csv(state: State<'_, AppState>, from: String, to: String) -> AppResult<String> {
    let actor = state.require(Role::Owner)?;
    validate_range(&from, &to)?;
    let conn = state.db()?;
    audit::write(
        &conn,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "audit.export",
            entity: Some("audit_log"),
            entity_id: Some(format!("{from}..{to}")),
            ..Default::default()
        },
    )?;
    reports::audit_csv(&conn, &from, &to)
}

#[tauri::command]
pub fn audit_verify(state: State<'_, AppState>) -> AppResult<crate::audit::ChainStatus> {
    state.require(Role::Owner)?;
    let conn = state.db()?;
    reports::verify(&conn)
}
