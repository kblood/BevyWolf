//! Everything about Wolfenstein 3-D that does not need a game engine: the original file formats,
//! the rule definitions, the world simulation and the OPL2 synthesizer.
//!
//! Ported from WolfSharp-WebXR, which is derived from WolfSharp by Ben McLean (GPL-3.0-or-later).

pub mod audio;
pub mod builtin;
pub mod data;
pub mod definition;
pub mod gamemap;
pub mod opl;
pub mod palette;
pub mod reader;
pub mod render;
pub mod retro;
pub mod rng;
pub mod vga;
pub mod voxels;
pub mod vswap;
pub mod world;

/// Everything that can go wrong while reading game files, as a message for the player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

macro_rules! fail {
    ($($argument:tt)*) => { return Err($crate::Error(format!($($argument)*))) };
}
pub(crate) use fail;
