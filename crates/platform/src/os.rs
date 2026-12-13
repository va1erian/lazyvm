//! The operating system's well-known places, for `lazy.os` (docs/os.md).
//!
//! LazyOS's `lazyvm-ui` installs its layout, taken from LazyOS's `fhs` crate,
//! before any program code runs; elsewhere nothing is installed and `lazy.os`
//! uses the Java system properties instead.

use std::sync::OnceLock;

/// Where things live on the installed system.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    /// The console an evidence line goes to, one write per line.
    pub console: &'static str,
    /// The directory for temporary files.
    pub temp: &'static str,
    /// The folder under a home that holds each app's data, by app id.
    pub app_data: &'static str,
    /// The folder under a home that is the user's desktop.
    pub desktop: &'static str,
}

/// One of [`Layout`]'s places, by the number `lazy.internal.os.Layout` asks with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Console = 0,
    Temp = 1,
    AppData = 2,
    Desktop = 3,
}

impl Place {
    pub fn from_index(index: i32) -> Option<Place> {
        [Place::Console, Place::Temp, Place::AppData, Place::Desktop]
            .into_iter()
            .find(|place| *place as i32 == index)
    }
}

static LAYOUT: OnceLock<Layout> = OnceLock::new();

/// Installs the system's layout; a second install is ignored.
pub fn install(layout: Layout) {
    let _ = LAYOUT.set(layout);
}

/// `place` on this system, or `None` where no layout is installed.
pub fn place(place: Place) -> Option<&'static str> {
    let layout = LAYOUT.get()?;
    Some(match place {
        Place::Console => layout.console,
        Place::Temp => layout.temp,
        Place::AppData => layout.app_data,
        Place::Desktop => layout.desktop,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_numbered_as_java_asks() {
        assert_eq!(Place::from_index(0), Some(Place::Console));
        assert_eq!(Place::from_index(3), Some(Place::Desktop));
        assert_eq!(Place::from_index(4), None);
        assert_eq!(Place::from_index(-1), None);
    }
}
