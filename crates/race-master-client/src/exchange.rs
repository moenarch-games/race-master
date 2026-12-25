//! Links, texts and files on their way in and out of the program.

pub use place::{ask, copy, open, save, take};

#[cfg(target_arch = "wasm32")]
mod place {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(raw_module = "./exchange.js")]
    extern "C" {
        /// What came in since the last call.
        pub fn take() -> Option<String>;
        #[wasm_bindgen(js_name = copy)]
        fn copy_text(text: &str);
        #[wasm_bindgen(js_name = save)]
        fn save_file(name: &str, text: &str);
        #[wasm_bindgen(js_name = open)]
        fn open_file();
        #[wasm_bindgen(js_name = ask)]
        fn ask_text();
    }

    /// Puts a text on the clipboard.
    ///
    /// # Errors
    ///
    /// Never: the page asks the player to copy it when the browser does not.
    pub fn copy(text: &str) -> Result<(), String> {
        copy_text(text);
        Ok(())
    }

    /// Writes a file; what to tell the player.
    ///
    /// # Errors
    ///
    /// Never: the browser tells itself.
    pub fn save(name: &str, text: &str) -> Result<String, String> {
        save_file(name, text);
        Ok(format!("{name} is among your downloads"))
    }

    /// Asks for a file; what to tell the player meanwhile.
    pub fn open() -> Option<&'static str> {
        open_file();
        None
    }

    /// Asks for a link or a text.
    ///
    /// # Errors
    ///
    /// Never.
    pub fn ask() -> Result<(), String> {
        ask_text();
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod place {
    use std::cell::RefCell;
    use std::path::Path;

    thread_local! {
        static GIVEN: RefCell<Option<String>> = const { RefCell::new(None) };
        /// It holds what was copied for as long as the program runs.
        static CLIPBOARD: RefCell<Option<arboard::Clipboard>> = const { RefCell::new(None) };
    }

    /// What came in since the last call.
    pub fn take() -> Option<String> {
        GIVEN.take()
    }

    /// Takes a file that was dropped onto the window.
    pub fn drop(path: &Path) -> Result<(), String> {
        let text = std::fs::read_to_string(path);
        let text = text.map_err(|error| format!("{}: {error}", path.display()))?;
        GIVEN.set(Some(text));
        Ok(())
    }

    fn clipboard<T>(
        work: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>,
    ) -> Result<T, String> {
        CLIPBOARD
            .with_borrow_mut(|clipboard| {
                if clipboard.is_none() {
                    *clipboard = Some(arboard::Clipboard::new()?);
                }
                work(clipboard.as_mut().expect("opened above"))
            })
            .map_err(|_| "There is no clipboard to read from".to_owned())
    }

    /// Puts a text on the clipboard.
    ///
    /// # Errors
    ///
    /// If there is none.
    pub fn copy(text: &str) -> Result<(), String> {
        clipboard(|clipboard| clipboard.set_text(text)).map_err(|_| {
            println!("{text}");
            "There is no clipboard: the link is on the terminal".to_owned()
        })
    }

    /// Writes a file into the folder the program was started in; what to tell the player.
    ///
    /// # Errors
    ///
    /// Why it could not.
    pub fn save(name: &str, text: &str) -> Result<String, String> {
        let folder = std::env::current_dir().map_err(|error| error.to_string())?;
        let path = folder.join(name);
        std::fs::write(&path, text).map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(format!("Written to {}", path.display()))
    }

    /// Asks for a file; what to tell the player meanwhile.
    pub fn open() -> Option<&'static str> {
        Some("Drop the file onto this window")
    }

    /// Takes the link or the text that was copied.
    ///
    /// # Errors
    ///
    /// If there is no text.
    pub fn ask() -> Result<(), String> {
        let text = clipboard(arboard::Clipboard::get_text)?;
        GIVEN.set(Some(text));
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use place::drop;
