//! What containers look like (project decision 38): their colours, their
//! mark (the icon drawn in the container's colour, decision 60 b, or a
//! dot in that colour), the pop-up that picks one for a workspace, and
//! the dialogs for adding, editing and deleting one. The rules are in
//! `containers`.

use objc2::rc::Retained;
use objc2::{MainThreadOnly, Message};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSColor, NSImage, NSImageSymbolConfiguration,
    NSMenuItem, NSPopUpButton,
};
use objc2_foundation::{MainThreadMarker, NSArray, NSPoint, NSRect, NSSize, NSString};

use crate::localization::{Text, text};
use crate::model::containers::{COLORS, Container};
use crate::ui::design::symbol_size;
use crate::ui::dialogs::icon_choices;
use crate::ui::dialogs::library_dialogs::form_with_widths;

/// Side of the square a container's mark is drawn on: every mark takes
/// the same room, so the names after them line up in a menu or a list
/// whatever the icon's own width.
pub const MARK_SIZE: f64 = 14.0;

/// The system colour for one of [`COLORS`]; it follows light and dark mode.
pub fn color(name: &str) -> Retained<NSColor> {
    match name {
        "turquoise" => NSColor::systemTealColor(),
        "green" => NSColor::systemGreenColor(),
        "yellow" => NSColor::systemYellowColor(),
        "orange" => NSColor::systemOrangeColor(),
        "red" => NSColor::systemRedColor(),
        "pink" => NSColor::systemPinkColor(),
        "purple" => NSColor::systemPurpleColor(),
        _ => NSColor::systemBlueColor(),
    }
}

fn color_label(name: &str) -> Text {
    match name {
        "turquoise" => Text::ColorTurquoise,
        "green" => Text::ColorGreen,
        "yellow" => Text::ColorYellow,
        "orange" => Text::ColorOrange,
        "red" => Text::ColorRed,
        "pink" => Text::ColorPink,
        "purple" => Text::ColorPurple,
        _ => Text::ColorBlue,
    }
}

/// A small filled circle in the container colour, for menus and lists.
pub fn dot(color_name: &str) -> Retained<NSImage> {
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str("circle.fill"),
        None,
    )
    .expect("SF Symbols ship with macOS");
    let colors = NSArray::from_retained_slice(&[color(color_name)]);
    let configuration = NSImageSymbolConfiguration::configurationWithPaletteColors(&colors)
        .configurationByApplyingConfiguration(
            &NSImageSymbolConfiguration::configurationWithPointSize_weight(9.0, unsafe {
                objc2_app_kit::NSFontWeightRegular
            }),
        );
    image
        .imageWithSymbolConfiguration(&configuration)
        .unwrap_or(image)
}

/// How a container is shown wherever it appears (the workspace dialog's
/// pop-up, the sidebar heading, Settings): its icon drawn in its colour,
/// or, when it has no icon (a container from before icons), the dot in
/// that colour. Either is centred on a [`MARK_SIZE`] square, and the icon
/// is the size of a symbol beside caption or callout text, so it reads
/// as large as the dot did.
pub fn mark(container: &Container) -> Retained<NSImage> {
    let image = icon(&container.symbol, &container.color).unwrap_or_else(|| dot(&container.color));
    centred(&image, MARK_SIZE)
}

/// `symbol` drawn in container colour `color_name`; `None` for no icon or
/// one this system cannot draw.
fn icon(symbol: &str, color_name: &str) -> Option<Retained<NSImage>> {
    if symbol.is_empty() {
        return None;
    }
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(symbol),
        None,
    )?;
    let colors = NSArray::from_retained_slice(&[color(color_name)]);
    let configuration = NSImageSymbolConfiguration::configurationWithPaletteColors(&colors)
        .configurationByApplyingConfiguration(
            &NSImageSymbolConfiguration::configurationWithPointSize_weight(
                symbol_size::SMALL,
                unsafe { objc2_app_kit::NSFontWeightMedium },
            ),
        );
    Some(
        image
            .imageWithSymbolConfiguration(&configuration)
            .unwrap_or(image),
    )
}

/// `image` centred on a square `side` points wide, drawn when shown, so
/// the container colour follows light and dark mode.
fn centred(image: &NSImage, side: f64) -> Retained<NSImage> {
    let source = image.retain();
    let draw = block2::RcBlock::new(move |bounds: NSRect| {
        let size = source.size();
        source.drawInRect(NSRect::new(
            NSPoint::new(
                bounds.origin.x + (bounds.size.width - size.width) / 2.0,
                bounds.origin.y + (bounds.size.height - size.height) / 2.0,
            ),
            size,
        ));
        objc2::runtime::Bool::YES
    });
    NSImage::imageWithSize_flipped_drawingHandler(NSSize::new(side, side), false, &draw)
}

/// A pop-up listing "None (shared cookies)" and every container, with
/// `selected` (a container id, or empty) chosen. Item tags index
/// `containers` plus one (0 is "None").
pub fn container_picker(
    containers: &[Container],
    selected: &str,
    mtm: MainThreadMarker,
) -> Retained<NSPopUpButton> {
    let popup =
        NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::ZERO, false);
    popup.addItemWithTitle(&NSString::from_str(text(Text::ContainerNone)));
    if let Some(menu) = popup.menu() {
        for container in containers {
            let item = NSMenuItem::new(mtm);
            item.setTitle(&NSString::from_str(&container.name));
            item.setImage(Some(&mark(container)));
            menu.addItem(&item);
        }
    }
    let index = containers
        .iter()
        .position(|container| container.id == selected)
        .map_or(0, |index| index + 1);
    popup.selectItemAtIndex(index as isize);
    popup
}

/// The container id a [`container_picker`] shows, or empty for none.
pub fn picked_container(popup: &NSPopUpButton, containers: &[Container]) -> String {
    usize::try_from(popup.indexOfSelectedItem())
        .ok()
        .and_then(|index| index.checked_sub(1))
        .and_then(|index| containers.get(index))
        .map(|container| container.id.clone())
        .unwrap_or_default()
}

/// A pop-up of the [`COLORS`] with their dots, `selected` chosen; with
/// `with_none`, "None" comes first (workspace colours may be none).
pub fn color_picker(
    selected: &str,
    with_none: bool,
    mtm: MainThreadMarker,
) -> Retained<NSPopUpButton> {
    let popup =
        NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::ZERO, false);
    if with_none {
        popup.addItemWithTitle(&NSString::from_str(text(Text::ColorNone)));
    }
    if let Some(menu) = popup.menu() {
        for name in COLORS {
            let item = NSMenuItem::new(mtm);
            item.setTitle(&NSString::from_str(text(color_label(name))));
            item.setImage(Some(&dot(name)));
            menu.addItem(&item);
        }
    }
    let offset = usize::from(with_none);
    let index = COLORS
        .iter()
        .position(|name| *name == selected)
        .map_or(0, |index| index + offset);
    popup.selectItemAtIndex(index as isize);
    popup
}

/// The colour a [`color_picker`] shows; empty for "None".
pub fn picked_color(popup: &NSPopUpButton, with_none: bool) -> String {
    let index = usize::try_from(popup.indexOfSelectedItem()).unwrap_or(0);
    let index = if with_none {
        match index.checked_sub(1) {
            Some(index) => index,
            None => return String::new(),
        }
    } else {
        index
    };
    COLORS.get(index).unwrap_or(&COLORS[0]).to_string()
}

/// What the user entered in the container dialog.
pub struct ContainerDetails {
    pub name: String,
    /// One of [`COLORS`].
    pub color: String,
    /// One of `icons::SYMBOLS`.
    pub symbol: String,
}

/// The icon a new container starts with in the dialog: a person, as the
/// Personal container has, since a container is a profile.
const NEW_CONTAINER_SYMBOL: &str = "person";

/// Asks for the name, colour and icon of a new container (`existing` is
/// `None`) or of `existing` (Settings > Containers > Edit…). `None` when
/// cancelled or left without a name.
pub fn ask_details(
    existing: Option<&Container>,
    mtm: MainThreadMarker,
) -> Option<ContainerDetails> {
    let (title, confirm) = match existing {
        Some(_) => (Text::ContainerEditTitle, Text::WorkspaceSave),
        None => (Text::ContainerNewTitle, Text::WorkspaceCreate),
    };
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(text(title)));
    alert.addButtonWithTitle(&NSString::from_str(text(confirm)));
    crate::ui::design::dialog::add_cancel_button(&alert);
    let width = icon_choices::CONTROL_WIDTH;
    let current_name = existing.map_or("", |container| container.name.as_str());
    let name = crate::ui::design::dialog::text_field(current_name, None, width, mtm);
    let name_field = name.input;
    let color_popup = color_picker(
        existing.map_or("", |container| container.color.as_str()),
        false,
        mtm,
    );
    let symbol = existing
        .map(|container| container.symbol.as_str())
        .filter(|symbol| !symbol.is_empty())
        .unwrap_or(NEW_CONTAINER_SYMBOL);
    let grid = icon_choices::icon_grid(symbol, mtm);
    let accessory = form_with_widths(
        &[
            (Text::WorkspaceName, name.surface),
            (
                Text::ContainerColor,
                Retained::into_super(Retained::into_super(Retained::into_super(
                    color_popup.clone(),
                ))),
            ),
            (Text::WorkspaceIcon, Retained::into_super(grid.clone())),
        ],
        icon_choices::LABEL_WIDTH,
        width,
        mtm,
    );
    alert.setAccessoryView(Some(&accessory));
    alert.window().setInitialFirstResponder(Some(&name_field));
    if alert.runModal() != NSAlertFirstButtonReturn {
        return None;
    }
    let name = name_field.stringValue().to_string();
    if name.trim().is_empty() {
        return None;
    }
    Some(ContainerDetails {
        name,
        color: picked_color(&color_popup, false),
        symbol: grid.selected_symbol(),
    })
}

/// Asks before deleting `container`.
pub fn confirm_delete(container: &Container, mtm: MainThreadMarker) -> bool {
    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str(
        &text(Text::WorkspaceDeleteTitle).replace("{name}", &container.name),
    ));
    alert.setInformativeText(&NSString::from_str(text(Text::ContainerDeleteMessage)));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::WorkspaceDelete)));
    crate::ui::design::dialog::add_cancel_button(&alert);
    alert.runModal() == NSAlertFirstButtonReturn
}

/// A new random UUID for a container's data store.
pub fn new_container_id() -> String {
    objc2_foundation::NSUUID::new()
        .UUIDString()
        .to_string()
        .to_ascii_lowercase()
}
