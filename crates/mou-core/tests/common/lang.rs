//! The language of a test: the sentences checked before M9 are Italian.
#![allow(dead_code)]

use mou_core::{Command, Engine, Lang};

/// Sets Italian, whatever the engine starts with. To be called right after `Engine::new`: it is
/// not an edit, so the history and the document stay as they are.
pub fn italian(engine: &mut Engine) {
    engine.submit(Command::SetLanguage { lang: Lang::It });
}
