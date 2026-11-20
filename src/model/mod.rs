//! Model layer: pure Rust rules and data with no AppKit or WebKit types.
//!
//! Everything here is unit tested and can be reasoned about without running
//! the app. The UI and service layers depend on these modules, never the
//! other way round.

pub mod address_input;
pub mod certificate_info;
pub mod command_palette;
pub mod connection_warning;
pub mod containers;
pub mod developer_tools;
pub mod download_rules;
pub mod find_matches;
pub mod history_days;
pub mod html_text;
pub mod https_only;
pub mod icon_contrast;
pub mod icons;
pub mod launch_arguments;
pub mod library_list;
pub mod live_folders;
pub mod media_capture;
pub mod minimum_font_size;
pub mod modified_click;
pub mod new_tab_page;
pub mod option_preview;
pub mod page_menu;
pub mod page_share;
pub mod page_source;
pub mod passwords;
pub mod pending_titles;
pub mod proxies;
pub mod search_engine;
pub mod search_shortcuts;
pub mod service_worker_as_page;
pub mod session;
pub mod share_format;
pub mod share_text;
pub mod shortcuts;
pub mod site_icon_cache;
pub mod site_permissions;
pub mod site_routes;
pub mod site_settings;
pub mod site_status;
pub mod site_styles;
pub mod suggestion_list;
pub mod tab_folders;
pub mod tab_list;
pub mod tab_moves;
pub mod tab_preview;
pub mod tab_sleep;
pub mod text_folding;
pub mod window_size;
pub mod workspace_themes;
pub mod workspaces;
pub mod zip_listing;
pub mod zoom;
