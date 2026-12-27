//! What outlives the program: a file of the player's, or an entry of the browser's local storage.

/// The things that are kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    Options,
    /// The player's own keys.
    Keys,
    /// Best times and their runs.
    Times,
    /// The player's own tracks.
    Tracks,
    /// The days and the challenges.
    Log,
}

pub use place::{clear, read, write};

#[cfg(not(target_arch = "wasm32"))]
mod place {
    use super::Kept;
    use std::path::PathBuf;

    fn path(what: Kept) -> Option<PathBuf> {
        let (variable, folder, file) = match what {
            Kept::Options => ("XDG_CONFIG_HOME", ".config", "options.json"),
            Kept::Keys => ("XDG_CONFIG_HOME", ".config", "keys.json"),
            Kept::Times => ("XDG_DATA_HOME", ".local/share", "times.json"),
            Kept::Tracks => ("XDG_DATA_HOME", ".local/share", "tracks.json"),
            Kept::Log => ("XDG_DATA_HOME", ".local/share", "log.json"),
        };
        let root = std::env::var_os(variable).map(PathBuf::from);
        let root = root.or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(folder)));
        Some(root?.join("race-master").join(file))
    }

    pub fn read(what: Kept) -> Option<String> {
        std::fs::read_to_string(path(what)?).ok()
    }

    /// # Errors
    ///
    /// Why it could not be written; what was kept before is still there.
    pub fn write(what: Kept, text: &str) -> Result<(), String> {
        let path = path(what).ok_or("there is no home folder")?;
        path.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| {
                // Never half a file, whatever happens in between.
                let fresh = path.with_extension("json.new");
                std::fs::write(&fresh, text)?;
                std::fs::rename(&fresh, &path)
            })
            .map_err(|error| format!("{}: {error}", path.display()))
    }

    pub fn clear(what: Kept) {
        if let Some(path) = path(what) {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod place {
    use super::Kept;

    const fn key(what: Kept) -> &'static str {
        match what {
            Kept::Options => "race-master.options",
            Kept::Keys => "race-master.keys",
            Kept::Times => "race-master.times",
            Kept::Tracks => "race-master.tracks",
            Kept::Log => "race-master.log",
        }
    }

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    pub fn read(what: Kept) -> Option<String> {
        storage()?.get_item(key(what)).ok()?
    }

    /// # Errors
    ///
    /// If the browser keeps nothing for the page or has no room left.
    pub fn write(what: Kept, text: &str) -> Result<(), String> {
        let storage = storage().ok_or("the browser keeps nothing for this page")?;
        let set = storage.set_item(key(what), text);
        set.map_err(|_| "the browser has no room for it".to_owned())
    }

    pub fn clear(what: Kept) {
        if let Some(storage) = storage() {
            let _ = storage.remove_item(key(what));
        }
    }
}
