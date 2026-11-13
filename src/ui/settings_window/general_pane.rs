//! The General pane: language, search engine and default browser.

use super::*;

impl SettingsWindowController {
    pub(super) fn language_popup(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let mut languages = vec![text(Text::MenuLanguageSystem)];
        languages.extend(Language::ALL.iter().map(|language| language.native_name()));
        let selected_language = match settings::language_preference() {
            LanguagePreference::System => 0,
            LanguagePreference::Fixed(language) => {
                Language::ALL
                    .iter()
                    .position(|candidate| *candidate == language)
                    .unwrap_or(0)
                    + 1
            }
        };
        into_view(self.popup(&languages, selected_language, sel!(languageChanged:), mtm))
    }

    pub(super) fn search_engine_popup(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let engine_names: Vec<&str> = SearchEngine::ALL
            .iter()
            .map(|engine| engine.name())
            .collect();
        let current_engine = SearchEngine::ALL
            .iter()
            .position(|engine| *engine == settings::search_engine())
            .unwrap_or(0);
        into_view(self.popup(
            &engine_names,
            current_engine,
            sel!(searchEngineChanged:),
            mtm,
        ))
    }

    /// The current default browser and the button that makes wong the
    /// default, disabled when it would change nothing.
    pub(super) fn default_browser_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let state = crate::services::default_browser::current_state();
        let status = match &state {
            DefaultBrowserState::IsDefault => text(Text::SettingsIsDefault).to_string(),
            DefaultBrowserState::Other(name) => {
                text(Text::SettingsDefaultIsOther).replace("{name}", name)
            }
            DefaultBrowserState::NoneSet => text(Text::SettingsDefaultNoneSet).to_string(),
            DefaultBrowserState::NotInstalled => {
                text(Text::SettingsDefaultNotInstalled).to_string()
            }
        };
        let label = NSTextField::wrappingLabelWithString(&NSString::from_str(&status), mtm);
        label.setPreferredMaxLayoutWidth(CONTROL_WIDTH + 60.0);
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(text(Text::SettingsMakeDefault)),
                Some(self),
                Some(sel!(makeDefaultBrowser:)),
                mtm,
            )
        };
        button.setEnabled(state.can_make_default());
        let mut rows = vec![into_view(label), into_view(button)];
        if state.can_make_default() {
            rows.push(note(Text::SettingsDefaultNote, mtm));
        }
        stacked(rows, mtm)
    }
}
