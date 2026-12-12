//! AI racing kernel for multi-car World Tour circuits.

pub mod driver;
pub mod grid;
pub mod line;
pub mod standings;
pub mod track;

pub use driver::{
    AiDriver, CarPerformance, Difficulty, DriverProfile, DriverStyle, OpponentView, RaceContext,
};
pub use grid::{grid_slots, GridConfig, SplitMix64};
pub use line::{racing_line, speed_profile};
pub use standings::{ProgressTracker, RaceStandings, StandingEntry};
pub use track::{RaceTrack, TrackFrame, TrackSample};
