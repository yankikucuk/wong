//! The General pane: language and search engine, the search engines the
//! user added, where downloads go, the default browser and the Developer
//! switch, each section a card of rows (ADR 0040).

use super::form::note_row;
use super::*;

impl SettingsWindowController {
    /// The pane's sections.
    pub(super) fn general_pane(&self, content: &mut PaneContent, mtm: MainThreadMarker) {
        content.card(vec![
            self.popup_row(Text::SettingsLanguage, None, self.language_popup(mtm), mtm),
            self.popup_row(
                Text::SettingsSearchEngine,
                None,
                self.search_engine_popup(mtm),
                mtm,
            ),
        ]);
        content.section(text(Text::SettingsSearchEngines));
        content.card(self.custom_engines_rows(mtm));
        content.section(text(Text::SettingsDownloads));
        content.card(self.downloads_rows(mtm));
        content.section(text(Text::SettingsDefaultBrowser));
        content.card(vec![self.default_browser_row(mtm)]);
        content.section(text(Text::SettingsDeveloper));
        content.card(vec![self.switch_row(
            text(Text::SettingsDeveloperSwitch),
            Some(Text::SettingsDeveloperNote),
            settings::developer_tools(),
            sel!(developerToolsToggled:),
            mtm,
        )]);
    }

    /// The interface language: "System" first, then `Language::ALL` in
    /// each language's own name (`languageChanged:` reads that order).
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
        self.popup(&languages, selected_language, sel!(languageChanged:), mtm)
    }

    /// The default search engine: the built-in ones, then the ones the
    /// user added. The pop-up's items are in the order of
    /// `SearchEngines::choices`.
    pub(super) fn search_engine_popup(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let engines = settings::search_engines();
        let choices = engines.choices();
        let engine_names: Vec<&str> = choices.iter().map(|(_, name)| name.as_str()).collect();
        let current_engine = choices
            .iter()
            .position(|(code, _)| *code == engines.default_code())
            .unwrap_or(0);
        self.popup(
            &engine_names,
            current_engine,
            sel!(searchEngineChanged:),
            mtm,
        )
    }

    /// The search engines the user added (decision 57): one row each
    /// with its address under its name and "Remove", then the row that
    /// adds one, and the note.
    fn custom_engines_rows(&self, mtm: MainThreadMarker) -> Vec<Retained<NSView>> {
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        for engine in settings::search_engines().custom() {
            let (remove_button, remove) =
                self.row_button(text(Text::SettingsRemove), sel!(removeSearchEngine:), mtm);
            remove.setIdentifier(Some(&NSString::from_str(&engine.name)));
            name_row_button(&remove, Text::SettingsRemove, &engine.name);
            rows.push(self.item_row(
                &engine.name,
                Some(&engine.address),
                vec![remove_button],
                mtm,
            ));
        }
        let (add, _) = self.row_button(
            text(Text::SettingsAddSearchEngine),
            sel!(addSearchEngine:),
            mtm,
        );
        if rows.is_empty() {
            rows.push(
                Row::new(text(Text::SettingsNoSearchEngines))
                    .with_trailing(add)
                    .build(CONTENT_WIDTH, mtm),
            );
        } else {
            rows.push(grouped::content_row(&add, CONTENT_WIDTH, space::SMALL, mtm));
        }
        rows.push(note_row(Text::SettingsSearchEnginesNote, mtm));
        rows
    }

    /// "Add Search Engine…": asks for name and address until
    /// they pass the check or the dialog is cancelled, then adds the
    /// engine.
    pub(super) fn add_search_engine(&self) {
        let mut typed = crate::ui::dialogs::search_engine_dialog::TypedEngine::default();
        let mut problem = None;
        loop {
            let Some(answer) =
                crate::ui::dialogs::search_engine_dialog::ask(&typed, problem, self.mtm())
            else {
                return;
            };
            let mut engines = settings::search_engines();
            match engines.add(&answer.name, &answer.address) {
                Ok(()) => {
                    settings::set_search_engines(&engines);
                    return;
                }
                Err(found) => {
                    problem = Some(found);
                    typed = answer;
                }
            }
        }
    }

    /// Where downloads go (decision 57): the folder with "Choose…"
    /// (and "Use Downloads" while another folder is chosen), the switch
    /// that asks for each file's place, and a note on what stays the
    /// same wherever a file is saved.
    fn downloads_rows(&self, mtm: MainThreadMarker) -> Vec<Retained<NSView>> {
        let standard = crate::services::downloads::file_names::downloads_folder();
        let chosen = settings::download_folder();
        let home = std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_default();
        let shown = crate::model::download_rules::display_folder(
            chosen.as_deref().unwrap_or(&standard),
            &home,
        );
        let description = text(Text::SettingsDownloadsSaveTo).replace("{folder}", &shown);
        let mut folder_row = Row::new(&description);
        if chosen.is_some() {
            let (use_standard, _) = self.row_button(
                text(Text::SettingsDownloadsUseStandard),
                sel!(useStandardDownloadFolder:),
                mtm,
            );
            folder_row = folder_row.with_trailing(use_standard);
        }
        let (choose, _) = self.row_button(
            text(Text::SettingsDownloadsChoose),
            sel!(chooseDownloadFolder:),
            mtm,
        );
        let folder_row = folder_row.with_trailing(choose).build(CONTENT_WIDTH, mtm);
        folder_row.setToolTip(Some(&NSString::from_str(&description)));
        vec![
            folder_row,
            self.switch_row(
                text(Text::SettingsDownloadsAsk),
                Some(Text::SettingsDownloadsNote),
                settings::ask_where_to_save(),
                sel!(askWhereToSaveToggled:),
                mtm,
            ),
        ]
    }

    /// The current default browser and the button that makes wong the
    /// default, unavailable when it would change nothing; while it can,
    /// the note says macOS asks to confirm.
    fn default_browser_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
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
        let (make_default, button) = self.row_button(
            text(Text::SettingsMakeDefault),
            sel!(makeDefaultBrowser:),
            mtm,
        );
        button.setEnabled(state.can_make_default());
        let mut row = Row::new(&status);
        if state.can_make_default() {
            row = row.with_subtitle(text(Text::SettingsDefaultNote));
        }
        row.with_trailing(make_default).build(CONTENT_WIDTH, mtm)
    }
}
