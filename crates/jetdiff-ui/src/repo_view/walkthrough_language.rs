//! The language a walkthrough is written in, chosen in the question before it is written. The
//! language in the settings is chosen at first, and the last one chosen is kept for the next.

use gpui::{Context, Div};

use super::RepoView;
use crate::button_group::{self, Button};
use crate::settings::Settings;
use crate::theme::UiPalette;

/// What the button says, and the language the model is told to write in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Language {
    pub(super) label: String,
    pub(super) name: String,
}

impl Language {
    fn new(label: &str, name: &str) -> Self {
        Self {
            label: label.to_owned(),
            name: name.to_owned(),
        }
    }

    fn is(&self, language: &str) -> bool {
        self.label.eq_ignore_ascii_case(language) || self.name.eq_ignore_ascii_case(language)
    }
}

/// English and Norwegian, and the settings' language in front if it is neither.
pub(super) fn languages(configured: &str) -> Vec<Language> {
    let mut languages = vec![
        Language::new("English", "English"),
        Language::new("Norsk", "Norwegian Bokmål"),
    ];
    if !languages.iter().any(|language| language.is(configured)) {
        languages.insert(0, Language::new(configured, configured));
    }
    languages
}

impl RepoView {
    pub(super) fn walkthrough_languages(&self, cx: &gpui::App) -> Vec<Language> {
        languages(&cx.global::<Settings>().walkthrough.language)
    }

    /// The one chosen, or else the settings' language.
    pub(super) fn walkthrough_language(&self, cx: &gpui::App) -> Language {
        let languages = self.walkthrough_languages(cx);
        let configured = &cx.global::<Settings>().walkthrough.language;
        let chosen = self.walkthrough_language.as_deref().unwrap_or(configured);
        languages
            .iter()
            .find(|language| language.is(chosen))
            .unwrap_or(&languages[0])
            .clone()
    }

    /// The names to look for a walkthrough written before in, the chosen one first.
    pub(super) fn walkthrough_lookup_order(&self, cx: &gpui::App) -> Vec<String> {
        let chosen = self.walkthrough_language(cx);
        let mut names = vec![chosen.name.clone()];
        names.extend(
            self.walkthrough_languages(cx)
                .into_iter()
                .filter(|language| *language != chosen)
                .map(|language| language.name),
        );
        names
    }

    pub(super) fn choose_walkthrough_language(&mut self, name: String, cx: &mut Context<Self>) {
        self.walkthrough_language = Some(name);
        cx.notify();
    }

    /// Tab, ← and → in the question go to the next or the previous language.
    pub(super) fn step_walkthrough_language(&mut self, forward: bool, cx: &mut Context<Self>) {
        let languages = self.walkthrough_languages(cx);
        let chosen = self.walkthrough_language(cx);
        let index = languages
            .iter()
            .position(|language| *language == chosen)
            .unwrap_or(0);
        let count = languages.len();
        let next = if forward {
            (index + 1) % count
        } else {
            (index + count - 1) % count
        };
        self.choose_walkthrough_language(languages[next].name.clone(), cx);
    }

    pub(super) fn walkthrough_language_switch(
        &self,
        palette: &UiPalette,
        scale: f32,
        cx: &Context<Self>,
    ) -> Div {
        let chosen = self.walkthrough_language(cx);
        let buttons = self
            .walkthrough_languages(cx)
            .into_iter()
            .map(|language| {
                let view = cx.entity().downgrade();
                let active = language == chosen;
                let name = language.name.clone();
                Button::new(language.label, move |_, _, cx| {
                    let name = name.clone();
                    let _ = view.update(cx, |view, cx| view.choose_walkthrough_language(name, cx));
                })
                .active(active)
            })
            .collect();
        button_group::group("walkthrough_language", buttons, palette, scale)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_and_norwegian_without_another_language_in_the_settings() {
        let labels: Vec<String> = languages("english").into_iter().map(|l| l.label).collect();
        assert_eq!(labels, ["English", "Norsk"]);
    }

    #[test]
    fn the_settings_language_comes_first_when_it_is_another() {
        let first = languages("Svenska").remove(0);
        assert_eq!(first, Language::new("Svenska", "Svenska"));
    }
}
