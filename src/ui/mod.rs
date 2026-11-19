//! Interface layer: windows, views and dialogs built with AppKit.
//!
//! - `browser_window`: one browser window with its tabs, toolbar and web views.
//! - `settings_window`: the Settings window (⌘,) and its panes.
//! - `welcome_window`: the first-launch tour.
//! - `design`: the design system: tokens and shared controls (ADR 0030).
//! - `dialogs`: modal sheets shared by several windows.
//! - `extensions`: web extensions; WebKit's extension controller opens
//!   tabs and windows, so it lives with them.
//! - `verification_codes`: adding and importing two-step verification
//!   codes, shared by Settings and the field menu (ADR 0049).
pub mod browser_window;
pub mod design;
pub mod dialogs;
pub mod extensions;
pub mod settings_window;
pub mod verification_codes;
pub mod welcome_window;
