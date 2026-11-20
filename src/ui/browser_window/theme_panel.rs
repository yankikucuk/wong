//! The workspace theme panel (project decision 42), like Zen's gradient
//! generator: Window > Workspace Theme… opens a panel for the shown
//! workspace with ready-made gradients, one to three colour wells and a
//! strength slider. Every change is saved and shown at once in every
//! window showing the workspace; "No theme" goes back to the plain
//! colour. The model is `workspace_themes`.
//!
//! It is a panel of the shared kind (`design::panel`, decision 55); it
//! used to be a small titled utility window.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AllocAnyThread, DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{
    NSButton, NSColor, NSColorSpace, NSColorWell, NSColorWellStyle, NSControlSize, NSImage,
    NSLayoutAttribute, NSPopUpButton, NSSlider, NSStackView, NSUserInterfaceLayoutOrientation,
    NSView,
};
use objc2_foundation::{MainThreadMarker, NSRect, NSSize, NSString};

use super::BrowserWindowController;
use super::floating_panel::PanelKind;
use crate::localization::{Text, text};
use crate::model::workspace_themes::{
    MAXIMUM_COLORS, MAXIMUM_INTENSITY, MINIMUM_INTENSITY, PRESETS, Theme, parse_hex, to_hex,
};
use crate::services::settings;
use crate::ui::design::colors as design_colors;
use crate::ui::design::panel::{self, Panel, RowContent};
use crate::ui::design::theme::shade::user_color;
use crate::ui::design::{palette, radius, space};

/// Ready-made gradients in one row of the grid.
const PRESETS_PER_ROW: usize = 4;
/// Between two swatches of the ready-made gradients.
const SWATCH_GAP: f64 = space::SMALL;
/// Four swatches and their gaps fill the panel's width.
const SWATCH_SIZE: f64 =
    (panel::CONTENT_WIDTH - (PRESETS_PER_ROW - 1) as f64 * SWATCH_GAP) / PRESETS_PER_ROW as f64;
/// Width of a colour well in its row.
const WELL_WIDTH: f64 = 36.0;
/// Height of a colour well in its row.
const WELL_HEIGHT: f64 = 22.0;

/// The open panel's workspace and the controls that are read back.
pub struct ThemePanel {
    /// The workspace the panel edits: the one shown when it opened.
    workspace: String,
    /// How many colours the theme has (the selected index plus one).
    count: Retained<NSPopUpButton>,
    /// One well per possible colour; only the first `count` are shown.
    wells: Vec<Retained<NSColorWell>>,
    /// The theme's intensity.
    strength: Retained<NSSlider>,
}

impl BrowserWindowController {
    /// Window > Workspace Theme…: opens the panel, or closes it when it
    /// is open.
    pub(super) fn show_theme_panel(&self) {
        if self.open_panel_kind() == Some(PanelKind::Theme) {
            self.dismiss_panel();
            return;
        }
        let workspace = self.workspace_id();
        let Some(current) = settings::workspaces().get(&workspace).cloned() else {
            return;
        };
        let mtm = self.mtm();
        let theme = current
            .theme
            .clone()
            .unwrap_or_else(|| Theme::from_preset(&PRESETS[0]));
        let panel = Panel::new(mtm);
        let (count, wells, strength) = fill_theme_panel(
            &panel,
            &current.name,
            &theme,
            &palette::ACCENT.color(),
            self,
            mtm,
        );
        self.present_panel(PanelKind::Theme, panel);
        // After presenting: closing the panel that was open clears this.
        *self.ivars().theme_panel.borrow_mut() = Some(ThemePanel {
            workspace,
            count,
            wells,
            strength,
        });
    }

    /// The theme panel went away (`floating_panel`): its colour wells let
    /// go of the system colour panel, and the controls are forgotten.
    pub(super) fn theme_panel_closed(&self) {
        if let Some(closed) = self.ivars().theme_panel.borrow_mut().take() {
            for well in &closed.wells {
                well.deactivate();
            }
        }
    }

    /// A ready-made gradient was chosen (the tag is its index).
    pub(super) fn theme_preset_chosen(&self, index: usize) {
        let Some(preset) = PRESETS.get(index) else {
            return;
        };
        let mut theme = Theme::from_preset(preset);
        if let Some(open) = self.ivars().theme_panel.borrow().as_ref() {
            theme.intensity = intensity_of(&open.strength);
            show_theme(&open.count, &open.wells, &open.strength, &theme);
        }
        self.save_theme(Some(theme));
    }

    /// The colour count, a colour well or the strength changed.
    pub(super) fn theme_controls_changed(&self) {
        let theme = {
            let open_panel = self.ivars().theme_panel.borrow();
            let Some(open) = open_panel.as_ref() else {
                return;
            };
            show_wells(&open.count, &open.wells);
            read_controls(open)
        };
        self.save_theme(Some(theme));
    }

    /// No Theme: the workspace goes back to its plain colour.
    pub(super) fn clear_theme(&self) {
        self.save_theme(None);
    }

    /// Stores `theme` (`None`: no theme) for the panel's workspace and
    /// redraws every window. Does nothing once the panel is closed, so a
    /// late control action cannot change a workspace nobody is editing.
    fn save_theme(&self, theme: Option<Theme>) {
        let Some(workspace) = self
            .ivars()
            .theme_panel
            .borrow()
            .as_ref()
            .map(|open| open.workspace.clone())
        else {
            return;
        };
        let mut workspaces = settings::workspaces();
        workspaces.set_theme(&workspace, theme);
        settings::set_workspaces(&workspaces);
        Self::workspaces_changed();
    }
}

/// Puts the theme panel's blocks into `panel` and returns the controls
/// read back later: the colour count, the wells and the strength.
fn fill_theme_panel(
    panel: &Panel,
    workspace_name: &str,
    theme: &Theme,
    accent: &NSColor,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> (
    Retained<NSPopUpButton>,
    Vec<Retained<NSColorWell>>,
    Retained<NSSlider>,
) {
    panel.add(&panel::header(
        None,
        &text(Text::ThemeTitle).replace("{name}", workspace_name),
        None,
        None,
        mtm,
    ));
    panel.add(&preset_grid(target, mtm));

    let count = NSPopUpButton::new(mtm);
    count.setControlSize(NSControlSize::Small);
    for number in 1..=MAXIMUM_COLORS {
        count.addItemWithTitle(&NSString::from_str(&number.to_string()));
    }
    unsafe {
        count.setTarget(Some(target));
        count.setAction(Some(sel!(themeControlsChanged:)));
    }
    // The wells stand before the count, so the row reads "these colours,
    // this many of them".
    let colours = NSStackView::new(mtm);
    colours.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    colours.setAlignment(NSLayoutAttribute::CenterY);
    colours.setSpacing(space::TIGHT);
    let mut wells = Vec::new();
    for index in 0..MAXIMUM_COLORS {
        let well = NSColorWell::colorWellWithStyle(NSColorWellStyle::Minimal, mtm);
        well.setTag(index as isize);
        unsafe {
            well.setTarget(Some(target));
            well.setAction(Some(sel!(themeControlsChanged:)));
        }
        for constraint in [
            well.widthAnchor().constraintEqualToConstant(WELL_WIDTH),
            well.heightAnchor().constraintEqualToConstant(WELL_HEIGHT),
        ] {
            constraint.setActive(true);
        }
        colours.addArrangedSubview(&well);
        wells.push(well);
    }
    colours.addArrangedSubview(&count);

    let strength = panel::slider(
        f64::from(theme.intensity),
        f64::from(MINIMUM_INTENSITY),
        f64::from(MAXIMUM_INTENSITY),
        accent,
        sel!(themeControlsChanged:),
        target,
        mtm,
    );
    panel.add(&panel::group(
        &[
            control_row(Text::ThemeColorCount, &colours, mtm),
            control_row(Text::ThemeStrength, &strength, mtm),
        ],
        mtm,
    ));
    let (no_theme, _) = panel::action_row(
        &RowContent {
            title: text(Text::ThemeNone),
            ..RowContent::default()
        },
        sel!(clearWorkspaceTheme:),
        target,
        mtm,
    );
    panel.add(&panel::group(&[no_theme], mtm));

    show_theme(&count, &wells, &strength, theme);
    (count, wells, strength)
}

/// The ready-made gradients as swatches, four in a row. A swatch's tag
/// is its preset's index.
fn preset_grid(target: &AnyObject, mtm: MainThreadMarker) -> Retained<NSView> {
    let grid = NSStackView::new(mtm);
    grid.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    grid.setAlignment(NSLayoutAttribute::Leading);
    grid.setSpacing(SWATCH_GAP);
    for (row_number, presets) in PRESETS.chunks(PRESETS_PER_ROW).enumerate() {
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setSpacing(SWATCH_GAP);
        for (column, preset) in presets.iter().enumerate() {
            let button = unsafe {
                NSButton::buttonWithImage_target_action(
                    &swatch(preset.colors),
                    Some(target),
                    Some(sel!(themePresetChosen:)),
                    mtm,
                )
            };
            button.setBordered(false);
            button.setTag((row_number * PRESETS_PER_ROW + column) as isize);
            button.setToolTip(Some(&NSString::from_str(preset.name)));
            objc2_app_kit::NSAccessibility::setAccessibilityLabel(
                &*button,
                Some(&NSString::from_str(preset.name)),
            );
            row.addArrangedSubview(&button);
        }
        grid.addArrangedSubview(&row);
    }
    Retained::into_super(grid)
}

/// A row of the controls group: a name and its control.
fn control_row(name: Text, control: &NSView, mtm: MainThreadMarker) -> Retained<NSView> {
    panel::row(
        &RowContent {
            title: text(name),
            trailing: Some(control),
            ..RowContent::default()
        },
        mtm,
    )
}

/// Shows `theme` in the panel's controls.
fn show_theme(
    count: &NSPopUpButton,
    wells: &[Retained<NSColorWell>],
    strength: &NSSlider,
    theme: &Theme,
) {
    count.selectItemAtIndex(theme.colors.len().clamp(1, MAXIMUM_COLORS) as isize - 1);
    for (well, (red, green, blue)) in wells.iter().zip(theme.components()) {
        well.setColor(&user_color(red, green, blue));
    }
    strength.setIntValue(i32::from(theme.intensity));
    show_wells(count, wells);
}

/// Only as many wells as the colour count shows.
fn show_wells(count: &NSPopUpButton, wells: &[Retained<NSColorWell>]) {
    let shown = usize::try_from(count.indexOfSelectedItem()).unwrap_or(0) + 1;
    for (index, well) in wells.iter().enumerate() {
        well.setHidden(index >= shown);
    }
}

/// The theme the controls show now.
fn read_controls(open: &ThemePanel) -> Theme {
    let count = usize::try_from(open.count.indexOfSelectedItem()).unwrap_or(0) + 1;
    let colors = open
        .wells
        .iter()
        .take(count)
        .map(|well| {
            let color = well.color();
            let srgb = color
                .colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())
                .unwrap_or(color);
            to_hex(
                srgb.redComponent(),
                srgb.greenComponent(),
                srgb.blueComponent(),
            )
        })
        .collect();
    Theme {
        colors,
        intensity: intensity_of(&open.strength),
    }
}

/// The strength slider's value as a theme intensity, kept within the
/// model's limits.
fn intensity_of(strength: &NSSlider) -> u8 {
    strength
        .intValue()
        .clamp(i32::from(MINIMUM_INTENSITY), i32::from(MAXIMUM_INTENSITY)) as u8
}

/// The colours a swatch's gradient runs through. A gradient needs at least
/// two stops, so a single colour is doubled; a preset with no readable
/// colour (empty, or every value malformed) shows a quiet neutral swatch
/// instead of nothing.
fn gradient_stops(colors: &[Retained<NSColor>]) -> Vec<Retained<NSColor>> {
    match colors {
        [] => {
            let neutral = design_colors::HAIRLINE.color();
            vec![neutral.clone(), neutral]
        }
        [only] => vec![only.clone(), only.clone()],
        several => several.to_vec(),
    }
}

/// A rounded swatch of a preset's gradient.
fn swatch(colors: &[&str]) -> Retained<NSImage> {
    let colors: Vec<Retained<NSColor>> = colors
        .iter()
        .filter_map(|color| parse_hex(color))
        .map(|(red, green, blue)| user_color(red, green, blue))
        .collect();
    let handler = block2::RcBlock::new(move |rect: NSRect| -> objc2::runtime::Bool {
        let path = objc2_app_kit::NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
            rect,
            radius::ROW,
            radius::ROW,
        );
        let stops = gradient_stops(&colors);
        if let Some(gradient) = objc2_app_kit::NSGradient::initWithColors(
            objc2_app_kit::NSGradient::alloc(),
            &objc2_foundation::NSArray::from_retained_slice(&stops),
        ) {
            gradient.drawInBezierPath_angle(&path, -35.0);
        }
        objc2::runtime::Bool::YES
    });
    NSImage::imageWithSize_flipped_drawingHandler(
        NSSize::new(SWATCH_SIZE, SWATCH_SIZE),
        false,
        &handler,
    )
}
