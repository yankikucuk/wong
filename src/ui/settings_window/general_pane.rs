//! The General pane: language, search engine, the search engines the
//! user added, where downloads go, default browser and the Developer
//! switch.

use super::*;

/// Widest an added search engine's line gets, in points: what the
/// control column leaves beside the "Remove" button.
const CUSTOM_ENGINE_LABEL_WIDTH: f64 = 264.0;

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
        into_view(self.popup(
            &engine_names,
            current_engine,
            sel!(searchEngineChanged:),
            mtm,
        ))
    }

    /// The search engines the user added (decision 57): name, keyword
    /// and address of each with "Remove", and the button that adds one.
    pub(super) fn custom_engines_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        for engine in settings::search_engines().custom() {
            let description = match &engine.keyword {
                Some(keyword) => format!("{} ({keyword}) — {}", engine.name, engine.address),
                None => format!("{} — {}", engine.name, engine.address),
            };
            let label = controls::label(&description, type_size::BODY, Weight::Regular, mtm);
            // A long address is cut at its end, so the site it goes to
            // stays readable; the tooltip has it all.
            label.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingTail);
            label.setToolTip(Some(&NSString::from_str(&description)));
            label
                .widthAnchor()
                .constraintLessThanOrEqualToConstant(CUSTOM_ENGINE_LABEL_WIDTH)
                .setActive(true);
            let (remove_chip, remove) =
                self.row_button(text(Text::SettingsRemove), sel!(removeSearchEngine:), mtm);
            remove.setIdentifier(Some(&NSString::from_str(&engine.name)));
            name_row_button(&remove, Text::SettingsRemove, &engine.name);
            let row = NSStackView::new(mtm);
            row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
            row.setSpacing(space::SMALL);
            row.addArrangedSubview(&label);
            row.addArrangedSubview(&remove_chip);
            rows.push(Retained::into_super(row));
        }
        let (add_surface, _) = controls::push_button(
            text(Text::SettingsAddSearchEngine),
            false,
            sel!(addSearchEngine:),
            self,
            mtm,
        );
        rows.push(add_surface);
        rows.push(note(Text::SettingsSearchEnginesNote, mtm));
        stacked(rows, mtm)
    }

    /// "Add Search Engine…": asks for name, address and keyword until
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
            match engines.add(&answer.name, &answer.address, &answer.keyword) {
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
    pub(super) fn downloads_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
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
        let label = controls::label(&description, type_size::BODY, Weight::Regular, mtm);
        // A long path is cut in its middle, so the folder's own name
        // stays readable; the tooltip has it all.
        label.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingMiddle);
        label.setToolTip(Some(&NSString::from_str(&description)));
        label
            .widthAnchor()
            .constraintLessThanOrEqualToConstant(CONTROL_WIDTH + 60.0)
            .setActive(true);
        let buttons = NSStackView::new(mtm);
        buttons.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        buttons.setSpacing(space::SMALL);
        let (choose, _) = self.row_button(
            text(Text::SettingsDownloadsChoose),
            sel!(chooseDownloadFolder:),
            mtm,
        );
        buttons.addArrangedSubview(&choose);
        if chosen.is_some() {
            let (use_standard, _) = self.row_button(
                text(Text::SettingsDownloadsUseStandard),
                sel!(useStandardDownloadFolder:),
                mtm,
            );
            buttons.addArrangedSubview(&use_standard);
        }
        let ask = self.switch_row(
            text(Text::SettingsDownloadsAsk),
            settings::ask_where_to_save(),
            sel!(askWhereToSaveToggled:),
            None,
            mtm,
        );
        stacked(
            vec![
                into_view(label),
                Retained::into_super(buttons),
                ask,
                note(Text::SettingsDownloadsNote, mtm),
            ],
            mtm,
        )
    }

    /// The Developer switch (decision 57): off by default, with a note
    /// that says what switching it on opens up.
    pub(super) fn developer_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let switch = self.switch_row(
            text(Text::SettingsDeveloperSwitch),
            settings::developer_tools(),
            sel!(developerToolsToggled:),
            None,
            mtm,
        );
        stacked(vec![switch, note(Text::SettingsDeveloperNote, mtm)], mtm)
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
