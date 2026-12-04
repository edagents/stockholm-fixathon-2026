//! ai-hr: the HR manager of Norr Market, built on `ed-acp`. It shares the shop's world with
//! ai-boss and adds pay, scheduling, channels and deliveries.

pub mod guard;
pub mod profile;
pub mod tools;

pub use profile::{Hr, INFO};
