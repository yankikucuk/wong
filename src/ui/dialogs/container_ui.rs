//! What containers look like (project decision 38): their colours, the
//! pop-up that picks one for a workspace, and the dialogs for adding and
//! deleting one. The rules are in `containers`.

use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSColor, NSImage, NSImageSymbolConfiguration,
    NSMenuItem, NSPopUpButton,
};
use objc2_foundation::{MainThreadMarker, NSArray, NSRect, NSString};

use crate::localization::{Text, text};
use crate::model::containers::{COLORS, Container};
use crate::ui::dialogs::library_dialogs::form;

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
            item.setImage(Some(&dot(&container.color)));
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

/// How wide the name field is (`library_dialogs::form` gives every
/// control of a form this width).
const NAME_FIELD_WIDTH: f64 = 260.0;

/// Asks for a new container's name and colour. `None` when cancelled or
/// left without a name.
pub fn ask_new_container(mtm: MainThreadMarker) -> Option<(String, String)> {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(text(Text::ContainerNewTitle)));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::WorkspaceCreate)));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogCancel)));
    let name = crate::ui::design::dialog::text_field("", None, NAME_FIELD_WIDTH, mtm);
    let name_field = name.input;
    let color_popup = color_picker("", false, mtm);
    let accessory = form(
        &[
            (Text::WorkspaceName, name.surface),
            (
                Text::ContainerColor,
                Retained::into_super(Retained::into_super(Retained::into_super(
                    color_popup.clone(),
                ))),
            ),
        ],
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
    Some((name, picked_color(&color_popup, false)))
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
    alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogCancel)));
    alert.runModal() == NSAlertFirstButtonReturn
}

/// A new random UUID for a container's data store.
pub fn new_container_id() -> String {
    objc2_foundation::NSUUID::new()
        .UUIDString()
        .to_string()
        .to_ascii_lowercase()
}
