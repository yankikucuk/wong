//! The workspace theme panel (project decision 42), like Zen's gradient
//! generator: Window > Workspace Theme… opens a small panel for the shown
//! workspace with ready-made gradients, one to three colour wells and a
//! strength slider. Every change is saved and shown at once in every
//! window showing the workspace; No Theme goes back to the plain colour.
//! The model is `workspace_themes`.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AllocAnyThread, DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{
    NSBackingStoreType, NSButton, NSColor, NSColorSpace, NSColorWell, NSColorWellStyle, NSImage,
    NSPanel, NSPopUpButton, NSSlider, NSStackView, NSTextField, NSUserInterfaceLayoutOrientation,
    NSView, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};

use super::BrowserWindowController;
use crate::localization::{Text, text};
use crate::model::workspace_themes::{
    MAXIMUM_COLORS, MAXIMUM_INTENSITY, MINIMUM_INTENSITY, PRESETS, Theme, parse_hex, to_hex,
};
use crate::services::settings;
use crate::ui::design::space;

const SWATCH_SIZE: f64 = 44.0;
const PRESETS_PER_ROW: usize = 4;
/// The panel's content width; the stack's own fitting size leaves out
/// the slider row.
const PANEL_WIDTH: f64 = 300.0;

/// The open panel and the controls that are read back.
pub struct ThemePanel {
    panel: Retained<NSPanel>,
    workspace: String,
    count: Retained<NSPopUpButton>,
    wells: Vec<Retained<NSColorWell>>,
    strength: Retained<NSSlider>,
}

impl BrowserWindowController {
    /// Window > Workspace Theme….
    pub(super) fn show_theme_panel(&self) {
        let workspace = self.workspace_id();
        let Some(current) = settings::workspaces().get(&workspace).cloned() else {
            return;
        };
        if let Some(open) = self.ivars().theme_panel.borrow_mut().take() {
            open.panel.close();
        }
        let mtm = self.mtm();
        let theme = current
            .theme
            .clone()
            .unwrap_or_else(|| Theme::from_preset(&PRESETS[0]));
        let panel = theme_window(&current.name, mtm);
        let (content, count, wells, strength) = theme_controls(&theme, self, mtm);
        // Measured before the panel's own size can constrain it.
        let size = content.fittingSize();
        panel.setContentView(Some(&content));
        panel.setContentSize(size);
        if let Some(window) = self.ivars().window.get() {
            let frame = window.frame();
            panel.setFrameTopLeftPoint(NSPoint::new(
                frame.origin.x + frame.size.width - size.width - 40.0,
                frame.origin.y + frame.size.height - 60.0,
            ));
        }
        panel.makeKeyAndOrderFront(None);
        *self.ivars().theme_panel.borrow_mut() = Some(ThemePanel {
            panel,
            workspace,
            count,
            wells,
            strength,
        });
    }

    /// A ready-made gradient was chosen (the tag is its index).
    pub(super) fn theme_preset_chosen(&self, index: usize) {
        let Some(preset) = PRESETS.get(index) else {
            return;
        };
        let mut theme = Theme::from_preset(preset);
        if let Some(open) = self.ivars().theme_panel.borrow().as_ref() {
            theme.intensity = open
                .strength
                .intValue()
                .clamp(i32::from(MINIMUM_INTENSITY), i32::from(MAXIMUM_INTENSITY))
                as u8;
            set_controls(open, &theme);
        }
        self.save_theme(Some(theme));
    }

    /// The colour count, a colour well or the strength changed.
    pub(super) fn theme_controls_changed(&self) {
        let theme = self
            .ivars()
            .theme_panel
            .borrow()
            .as_ref()
            .map(read_controls);
        if let Some(open) = self.ivars().theme_panel.borrow().as_ref() {
            show_wells(open);
        }
        if let Some(theme) = theme {
            self.save_theme(Some(theme));
        }
    }

    /// No Theme: the workspace goes back to its plain colour.
    pub(super) fn clear_theme(&self) {
        self.save_theme(None);
    }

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

fn theme_window(workspace_name: &str, mtm: MainThreadMarker) -> Retained<NSPanel> {
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(mtm),
        NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(300.0, 300.0)),
        NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::UtilityWindow,
        NSBackingStoreType::Buffered,
        false,
    );
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setTitle(&NSString::from_str(
        &text(Text::ThemeTitle).replace("{name}", workspace_name),
    ));
    panel.setFloatingPanel(true);
    panel.setHidesOnDeactivate(true);
    panel
}

/// The panel's content and the controls read back later.
fn theme_controls(
    theme: &Theme,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> (
    Retained<NSView>,
    Retained<NSPopUpButton>,
    Vec<Retained<NSColorWell>>,
    Retained<NSSlider>,
) {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
    stack.setSpacing(space::MEDIUM);
    stack.setEdgeInsets(NSEdgeInsets {
        top: space::LARGE,
        left: space::LARGE,
        bottom: space::LARGE,
        right: space::LARGE,
    });
    for row_presets in PRESETS.chunks(PRESETS_PER_ROW).enumerate() {
        let (row_number, presets) = row_presets;
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setSpacing(space::SMALL);
        for (column, preset) in presets.iter().enumerate() {
            let button = unsafe {
                NSButton::buttonWithImage_target_action(
                    &swatch(preset.colors, mtm),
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
        stack.addArrangedSubview(&row);
    }

    let count = NSPopUpButton::new(mtm);
    for number in 1..=MAXIMUM_COLORS {
        count.addItemWithTitle(&NSString::from_str(&number.to_string()));
    }
    unsafe {
        count.setTarget(Some(target));
        count.setAction(Some(sel!(themeControlsChanged:)));
    }
    stack.addArrangedSubview(&labelled(Text::ThemeColorCount, &count, mtm));

    let wells_row = NSStackView::new(mtm);
    wells_row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    wells_row.setSpacing(space::SMALL);
    let mut wells = Vec::new();
    for index in 0..MAXIMUM_COLORS {
        let well = NSColorWell::colorWellWithStyle(NSColorWellStyle::Default, mtm);
        well.setTag(index as isize);
        unsafe {
            well.setTarget(Some(target));
            well.setAction(Some(sel!(themeControlsChanged:)));
        }
        wells_row.addArrangedSubview(&well);
        wells.push(well);
    }
    stack.addArrangedSubview(&wells_row);

    let strength = unsafe {
        NSSlider::sliderWithValue_minValue_maxValue_target_action(
            f64::from(theme.intensity),
            f64::from(MINIMUM_INTENSITY),
            f64::from(MAXIMUM_INTENSITY),
            Some(target),
            Some(sel!(themeControlsChanged:)),
            mtm,
        )
    };
    strength.setContinuous(true);
    strength
        .widthAnchor()
        .constraintEqualToConstant(170.0)
        .setActive(true);
    stack.addArrangedSubview(&labelled(Text::ThemeStrength, &strength, mtm));

    let clear = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(text(Text::ThemeNone)),
            Some(target),
            Some(sel!(clearWorkspaceTheme:)),
            mtm,
        )
    };
    stack.addArrangedSubview(&clear);
    stack
        .widthAnchor()
        .constraintEqualToConstant(PANEL_WIDTH)
        .setActive(true);

    show_theme(&count, &wells, &strength, theme);
    (Retained::into_super(stack), count, wells, strength)
}

/// Shows `theme` in the panel's controls.
fn set_controls(open: &ThemePanel, theme: &Theme) {
    show_theme(&open.count, &open.wells, &open.strength, theme);
}

fn show_theme(
    count: &NSPopUpButton,
    wells: &[Retained<NSColorWell>],
    strength: &NSSlider,
    theme: &Theme,
) {
    count.selectItemAtIndex(theme.colors.len().clamp(1, MAXIMUM_COLORS) as isize - 1);
    for (well, (red, green, blue)) in wells.iter().zip(theme.components()) {
        well.setColor(&NSColor::colorWithSRGBRed_green_blue_alpha(
            red, green, blue, 1.0,
        ));
    }
    strength.setIntValue(i32::from(theme.intensity));
    show_wells_for(count, wells);
}

/// Only as many wells as the colour count shows.
fn show_wells(open: &ThemePanel) {
    show_wells_for(&open.count, &open.wells);
}

fn show_wells_for(count: &NSPopUpButton, wells: &[Retained<NSColorWell>]) {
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
        intensity: open
            .strength
            .intValue()
            .clamp(i32::from(MINIMUM_INTENSITY), i32::from(MAXIMUM_INTENSITY))
            as u8,
    }
}

/// A rounded swatch of a preset's gradient.
fn swatch(colors: &[&str], _mtm: MainThreadMarker) -> Retained<NSImage> {
    let colors: Vec<Retained<NSColor>> = colors
        .iter()
        .filter_map(|color| parse_hex(color))
        .map(|(red, green, blue)| NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, 1.0))
        .collect();
    let handler = block2::RcBlock::new(move |rect: NSRect| -> objc2::runtime::Bool {
        let path = objc2_app_kit::NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
            rect, 10.0, 10.0,
        );
        let stops = if colors.len() == 1 {
            vec![colors[0].clone(), colors[0].clone()]
        } else {
            colors.clone()
        };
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

fn labelled(label: Text, control: &NSView, mtm: MainThreadMarker) -> Retained<NSView> {
    let row = NSStackView::new(mtm);
    row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    row.setSpacing(space::SMALL);
    let name = NSTextField::labelWithString(&NSString::from_str(text(label)), mtm);
    row.addArrangedSubview(&name);
    row.addArrangedSubview(control);
    Retained::into_super(row)
}
