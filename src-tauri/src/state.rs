use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use rusqlite::Connection;

use crate::auth::{OverrideStore, Role, SessionUser};
use crate::error::{AppError, AppResult};
use crate::sales::DiscountApproval;

/// Shared application state. A single connection behind a mutex is enough for a
/// single-counter POS and gives us serialized writes for free.
///
/// Lock order (to avoid deadlocks): `db` → `session` → `overrides` → `discount_approval`.
pub struct AppState {
    db: Mutex<Connection>,
    pub db_path: PathBuf,
    session: Mutex<Option<SessionUser>>,
    overrides: Mutex<OverrideStore>,
    /// Manager approval for a discount on the sale in progress (cleared on post/logout).
    discount_approval: Mutex<Option<DiscountApproval>>,
    /// This PC's license fingerprint (read once at start).
    pub machine: crate::license::Machine,
}

fn poisoned<T>(_: T) -> AppError {
    AppError::Internal("state lock poisoned".into())
}

impl AppState {
    pub fn new(conn: Connection, db_path: PathBuf) -> Self {
        Self {
            db: Mutex::new(conn),
            db_path,
            session: Mutex::new(None),
            overrides: Mutex::new(OverrideStore::default()),
            discount_approval: Mutex::new(None),
            machine: crate::license::this_machine(),
        }
    }

    pub fn db(&self) -> AppResult<MutexGuard<'_, Connection>> {
        self.db.lock().map_err(poisoned)
    }

    pub fn overrides(&self) -> AppResult<MutexGuard<'_, OverrideStore>> {
        self.overrides.lock().map_err(poisoned)
    }

    pub fn discount_approval(&self) -> AppResult<MutexGuard<'_, Option<DiscountApproval>>> {
        self.discount_approval.lock().map_err(poisoned)
    }

    pub fn current_user(&self) -> AppResult<Option<SessionUser>> {
        Ok(self.session.lock().map_err(poisoned)?.clone())
    }

    /// The signed-in user, or `Unauthenticated`.
    pub fn user(&self) -> AppResult<SessionUser> {
        self.current_user()?.ok_or(AppError::Unauthenticated)
    }

    /// The signed-in user, who must hold at least `min`.
    pub fn require(&self, min: Role) -> AppResult<SessionUser> {
        let user = self.user()?;
        user.require(min)?;
        Ok(user)
    }

    /// Refuses store-changing actions while AltPOS is unlicensed (read-only).
    pub fn require_license(&self, conn: &Connection) -> AppResult<()> {
        crate::license::require_active(conn, &self.machine)
    }

    pub fn set_session(&self, user: Option<SessionUser>) -> AppResult<()> {
        *self.session.lock().map_err(poisoned)? = user;
        self.overrides()?.clear();
        *self.discount_approval()? = None;
        Ok(())
    }
}
