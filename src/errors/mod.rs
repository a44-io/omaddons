//! Lua errors (`omaddons errors`): BugGrabber's SavedVariables, read by [`crate::lua`],
//! decoded into one typed model whatever version and client wrote them.

// The game writes the errors and their stacks: no index or slice in this module may
// panic (omad-36lxn). The few that index a list at a position just found or pushed say
// so where they allow it.
#![cfg_attr(not(test), deny(clippy::indexing_slicing))]

pub mod ack;
pub mod attribute;
pub mod buggrabber;
pub mod frames;
pub mod ledger;
pub mod locate;
pub mod memo;
pub mod observe;
pub mod sanitize;
pub mod suspect;

pub use buggrabber::{BugDb, BugEntry};
pub use observe::{AddonErrors, ErrorGroup, Observation, read_target};
