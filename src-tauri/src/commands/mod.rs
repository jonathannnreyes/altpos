//! Tauri `invoke()` command handlers. Keep these thin: resolve the session,
//! call a domain module, return serializable DTOs. Authorization lives in the
//! domain modules so it is unit-tested.

pub mod auth;
pub mod backups;
pub mod catalog;
pub mod checkout;
pub mod data_io;
pub mod inventory;
pub mod printing;
pub mod purchasing;
pub mod reports;
pub mod system;
pub mod users;
