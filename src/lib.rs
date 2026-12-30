//! Reads Grim Dawn savegames and game data and picks the best equipment
//! for a character from everything the player owns.

pub mod arc;
pub mod arz;
pub mod beep;
mod bytes;
pub mod character;
pub mod complete;
pub mod copies;
pub mod damage;
pub mod devote;
pub mod devotion;
pub mod error;
mod expr;
pub mod form;
pub mod game;
pub mod gear;
pub mod guide;
pub mod idle;
pub mod infer;
pub mod item;
pub mod itemdb;
pub mod launcher;
pub mod locked;
pub mod optimize;
pub mod paths;
pub mod plan;
pub mod pool;
pub mod quests;
pub mod rate;
pub mod recipes;
pub mod report;
pub mod resist;
pub mod roll;
pub mod save;
pub mod session;
pub mod settings;
pub mod shrines;
pub mod skills;
pub mod stash;
pub mod tough;
pub mod tree;
pub mod tui;
pub mod ui;
pub mod wizard;
pub mod world;

pub use error::Error;

/// Result type of this library.
pub type Result<T> = std::result::Result<T, Error>;
