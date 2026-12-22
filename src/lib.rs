//! A terminal built on gpui and alacritty_terminal.

pub mod app;
mod element;
pub mod feed;
mod field;
pub mod frame;
mod glyphs;
pub mod keys;
pub mod marks;
pub mod mouse;
pub mod palette;
pub mod panes;
pub mod prompt;
mod pty_loop;
pub mod screen;
pub mod session;
pub mod settings;
mod settings_view;
mod shell_integration;
pub mod tab_drag;
pub mod tab_strip;
pub mod tab_title;
pub mod tabs;
mod text_input;
pub mod title_bar;
pub mod view;
pub mod window_frame;
pub mod workspace;
