//! tinyasrSub core library.
//!
//! Everything that does not need a window lives here so it can be tested
//! on any platform: subtitle parsing, text cleaning, SRT writing,
//! settings, language packs and the translation job runner.

pub mod engine;
pub mod langpack;
pub mod output;
pub mod settings;
pub mod subtitle;
pub mod textprep;
pub mod wrap;

/// Owner page required by the brief.
pub const OWNER_URL: &str = "https://github.com/Nassami1?tab=repositories";
/// Upstream translation engine repository.
pub const TINYTRANSLATE_URL: &str = "https://github.com/dkaraush/tinytranslate";
/// Upstream commit that the bundled and downloadable packs come from.
pub const TINYTRANSLATE_COMMIT: &str = "7a5531ca12c0712394664dd7dc9f94d888c9a6c5";
/// Application version from Cargo.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
