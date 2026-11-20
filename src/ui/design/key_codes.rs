//! The virtual key codes wong's views compare `NSEvent::keyCode` with.
//!
//! A key code names a physical key (the `kVK_*` constants of Carbon's
//! `Events.h`), so it is the same on a Turkish, a US or any other layout,
//! which is why keys like Esc and Return are matched by code rather than by
//! the characters they type. They were defined again in every file that
//! handled a key; this is the one place they live now.

/// Return (`kVK_Return`).
pub const RETURN: u16 = 36;
/// The keypad's Enter (`kVK_ANSI_KeypadEnter`), which acts as Return.
pub const KEYPAD_ENTER: u16 = 76;
/// Esc (`kVK_Escape`).
pub const ESCAPE: u16 = 53;
/// Tab (`kVK_Tab`).
pub const TAB: u16 = 48;
/// Delete, the backspace key (`kVK_Delete`).
pub const DELETE: u16 = 51;
/// Forward delete, the ⌦ key (`kVK_ForwardDelete`).
pub const FORWARD_DELETE: u16 = 117;
/// The left arrow (`kVK_LeftArrow`).
pub const LEFT_ARROW: u16 = 123;
/// The right arrow (`kVK_RightArrow`).
pub const RIGHT_ARROW: u16 = 124;
/// The down arrow (`kVK_DownArrow`).
pub const DOWN_ARROW: u16 = 125;
/// The up arrow (`kVK_UpArrow`).
pub const UP_ARROW: u16 = 126;

/// Whether `key_code` is Return or the keypad's Enter, the two keys that
/// confirm.
pub fn is_return(key_code: u16) -> bool {
    key_code == RETURN || key_code == KEYPAD_ENTER
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_return_keys_confirm_and_nothing_else_does() {
        assert!(is_return(RETURN));
        assert!(is_return(KEYPAD_ENTER));
        assert!(!is_return(ESCAPE));
        assert!(!is_return(TAB));
    }
}
