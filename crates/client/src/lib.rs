//! Everything the app does, without a window: finding, classifying, sending
//! and getting back. The window (see app/) only calls [`engine::Engine::call`].

pub mod discover;
pub mod engine;
pub mod getback;
pub mod index;
pub mod meta;
pub mod net;
pub mod peek;
pub mod phone;
pub mod platform;
pub mod scan;
pub mod send;
pub mod takeout;
pub mod thumbs;
pub mod views;

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
