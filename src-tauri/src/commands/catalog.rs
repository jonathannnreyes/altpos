use chrono::Utc;
use tauri::State;

use crate::auth::Role;
use crate::catalog::{
    self, CatalogMeta, Category, CategoryInput, Product, ProductInput, SeedReport,
};
use crate::error::AppResult;
use crate::state::AppState;

#[tauri::command]
pub fn catalog_meta(state: State<'_, AppState>) -> AppResult<CatalogMeta> {
    state.user()?;
    Ok(catalog::meta())
}

/// Any signed-in user (checkout needs categories); inactive ones only for managers.
#[tauri::command]
pub fn categories_list(
    state: State<'_, AppState>,
    include_inactive: Option<bool>,
) -> AppResult<Vec<Category>> {
    let user = state.user()?;
    let include = include_inactive.unwrap_or(false) && user.role >= Role::Manager;
    let conn = state.db()?;
    catalog::list_categories(&conn, include)
}

#[tauri::command]
pub fn categories_save(
    state: State<'_, AppState>,
    id: Option<i64>,
    input: CategoryInput,
) -> AppResult<Category> {
    let actor = state.user()?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    catalog::save_category(&mut conn, &actor, id, &input, Utc::now())
}

#[tauri::command]
pub fn categories_delete(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    let actor = state.user()?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    catalog::delete_category(&mut conn, &actor, id)
}

#[tauri::command]
pub fn products_list(state: State<'_, AppState>) -> AppResult<Vec<Product>> {
    state.require(Role::Manager)?;
    let conn = state.db()?;
    catalog::list_products(&conn)
}

#[tauri::command]
pub fn products_search(
    state: State<'_, AppState>,
    query: String,
    category_id: Option<i64>,
    limit: Option<i64>,
) -> AppResult<Vec<Product>> {
    state.user()?;
    let conn = state.db()?;
    catalog::search_products(&conn, &query, category_id, limit.unwrap_or(120))
}

/// Products by id, for any signed-in user (e.g. reloading a held cart).
#[tauri::command]
pub fn products_by_ids(state: State<'_, AppState>, ids: Vec<i64>) -> AppResult<Vec<Product>> {
    state.user()?;
    let conn = state.db()?;
    ids.iter()
        .take(500)
        .map(|id| catalog::get_product(&conn, *id))
        .collect()
}

#[tauri::command]
pub fn products_lookup(state: State<'_, AppState>, code: String) -> AppResult<Option<Product>> {
    state.user()?;
    let conn = state.db()?;
    catalog::lookup(&conn, &code)
}

#[tauri::command]
pub fn products_save(
    state: State<'_, AppState>,
    id: Option<i64>,
    input: ProductInput,
) -> AppResult<Product> {
    let actor = state.user()?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    catalog::save_product(&mut conn, &actor, id, &input, Utc::now())
}

#[tauri::command]
pub fn products_set_active(
    state: State<'_, AppState>,
    id: i64,
    active: bool,
) -> AppResult<Product> {
    let actor = state.user()?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    catalog::set_product_active(&mut conn, &actor, id, active, Utc::now())
}

#[tauri::command]
pub fn catalog_seed_demo(state: State<'_, AppState>) -> AppResult<SeedReport> {
    let actor = state.user()?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    catalog::seed_demo(&mut conn, &actor, Utc::now())
}
