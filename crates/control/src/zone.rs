// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 The WeaveSignal contributors

//! The station's time zone, one setting (review 0025, S1). It lives in `playout_settings`,
//! where the studio's settings change it; a new station takes `publishing.zone` from the
//! configuration as its first value. Automation's clock hours, show slots, episode times and
//! the Schedule tab all read this one zone, so a show at 10:00 and automation's hour 10 are
//! the same hour.
//!
//! The settings file's zone is kept beside it (1.4, ADR-0298), so the studio can offer it back
//! where the zone in force differs. Going back to it is a choice like any other (ADR-0189): it
//! is saved as chosen, never left to follow the file, so a later change to the file cannot move
//! every show slot at a restart without anyone choosing it.

use std::sync::RwLock;

use jiff::tz::TimeZone;

/// The zone's IANA name, shared by the routes that need it, and the settings file's.
#[derive(Debug)]
pub struct StationZone {
    name: RwLock<String>,
    file: RwLock<String>,
}

impl StationZone {
    pub fn new(name: &str) -> Self {
        Self {
            name: RwLock::new(name.to_owned()),
            file: RwLock::new(name.to_owned()),
        }
    }

    /// The IANA name, such as `Europe/London`.
    pub fn name(&self) -> String {
        self.name.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// The zone itself; UTC if the name stopped resolving (both writers check it first).
    pub fn get(&self) -> TimeZone {
        TimeZone::get(&self.name()).unwrap_or(TimeZone::UTC)
    }

    pub fn set(&self, name: &str) {
        *self.name.write().unwrap_or_else(|p| p.into_inner()) = name.to_owned();
    }

    /// The settings file's zone (`publishing.zone`), as the station was started.
    pub fn file_name(&self) -> String {
        self.file.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub fn set_file(&self, name: &str) {
        *self.file.write().unwrap_or_else(|p| p.into_inner()) = name.to_owned();
    }
}

impl Default for StationZone {
    fn default() -> Self {
        Self::new("UTC")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_seen_by_every_holder() {
        let z = std::sync::Arc::new(StationZone::new("Europe/London"));
        let other = z.clone();
        z.set("America/New_York");
        assert_eq!(other.name(), "America/New_York");
        assert_eq!(other.get(), TimeZone::get("America/New_York").unwrap());
    }

    #[test]
    fn the_files_zone_is_kept_apart_from_the_one_in_force() {
        let z = StationZone::new("UTC");
        z.set_file("Europe/London");
        z.set("America/New_York");
        assert_eq!(z.file_name(), "Europe/London");
        assert_eq!(z.name(), "America/New_York");
    }
}
