//! ai-boss: the manager of Norr Market, a simulated boutique, built on `ed-acp`.

pub mod guard;
pub mod profile;
pub mod search;
pub mod tools;
pub mod world;

pub use profile::{Boss, INFO, compass_rule};
