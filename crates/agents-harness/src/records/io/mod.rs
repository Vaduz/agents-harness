//! What `records` reads and writes on the machine: the id in a clone's git directory, the claims, the records under the keys and set aside, and what a command may do with them.

pub mod access;
pub mod claims;
pub mod clone_id;
pub mod files;
pub mod moves;
pub mod notice;
pub mod others;
pub mod plan;
pub mod sources;
pub mod undo;
pub mod view;

#[cfg(test)]
mod tests;
