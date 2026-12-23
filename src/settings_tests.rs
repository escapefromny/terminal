use gpui::{TestAppContext, WindowBackgroundAppearance};

use super::*;
use alacritty_terminal::vte::ansi::CursorShape;

/// A settings file of its own, removed afterwards.
pub(super) struct File(pub PathBuf);

impl File {
    pub fn new(name: &str) -> Self {
        let folder = format!("terminal-settings-{name}-{}", std::process::id());
        Self(std::env::temp_dir().join(folder).join("terminal.toml"))
    }

    pub fn write(&self, text: &str) {
        fs::create_dir_all(self.0.parent().unwrap()).unwrap();
        fs::write(&self.0, text).unwrap();
    }

    pub fn read(&self) -> String {
        fs::read_to_string(&self.0).unwrap()
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0.parent().unwrap());
    }
}

fn read(text: &str) -> (Settings, Vec<String>) {
    Settings::read(&text.parse().unwrap())
}

#[test]
fn nothing_said_means_the_defaults() {
    for text in ["", "[font]", "[background]\n[unknown]\nkey = 1"] {
        assert_eq!(read(text), (Settings::default(), Vec::new()));
    }
}

#[test]
fn everything_is_read() {
    let (settings, problems) = read(
        "font = { family = \"Hack\", size = 14.5, minimum_contrast = false, weight = 500, line_height = 1.2 }\n\
         [prompt]\npinned = false\nhistory = false\nsuggestions = false\naccept = \"right\"\nhint = false\ncolors = false\n\
         [cursor]\nshape = \"underline\"\nblink = true\n\
         [window]\nrestore = false\ncustom_size = true\ncolumns = 100\nrows = 30\n\
         [background]\nopacity = 0.85\nblur = true\n\
         [theme]\nname = \"A\"\nfollow_system = true\nlight = \"B\"\ndark = \"C\"",
    );
    let expected = Settings {
        theme: "A".into(),
        follow_system: true,
        light_theme: "B".into(),
        dark_theme: "C".into(),
        minimum_contrast: false,
        font_weight: 500.0,
        line_height: 1.2,
        pinned_prompt: false,
        history: false,
        suggestions: false,
        accept_key: AcceptKey::Right,
        suggestion_hint: false,
        color_input: false,
        cursor: CursorShape::Underline,
        blink: true,
        restore: false,
        custom_size: true,
        columns: 100.0,
        rows: 30.0,
        font_family: Some("Hack".into()),
        font_size: 14.5,
        opacity: 0.85,
        blur: true,
    };
    assert_eq!((settings, problems.len()), (expected, 0));
}

#[test]
fn a_bad_value_is_reported_and_the_rest_still_counts() {
    let text = "[font]\nfamily = 3\nsize = 400\n[background]\nopacity = \"half\"\nblur = 1";
    let (settings, problems) = read(text);
    assert_eq!(settings, Settings::default());
    assert_eq!(problems.len(), 4, "{problems:?}");
    let (settings, problems) = read("[font]\nsize = 1\n[background]\nblur = true");
    assert!(settings.blur && settings.font_size == DEFAULT_SIZE);
    assert_eq!(problems, ["font.size should be from 6 to 40"]);
}

#[test]
fn whatever_is_written_can_be_read_again() {
    let mut document = DocumentMut::new();
    let (settings, _) = read(&TEMPLATE.replace("\n# ", "\n"));
    settings.write(&mut document);
    assert_eq!(Settings::read(&document), (settings, Vec::new()));
}

#[test]
fn a_cursor_has_to_be_one_there_is() {
    let (settings, problems) = read("[cursor]\nshape = \"star\"");
    assert_eq!(settings, Settings::default());
    assert_eq!(problems, ["cursor.shape should be block, bar or underline"]);
}

#[test]
fn a_suggestion_is_accepted_with_one_of_two_keys() {
    let (settings, problems) = read("[prompt]\naccept = \"enter\"");
    assert_eq!(settings, Settings::default());
    assert_eq!(problems, ["prompt.accept should be tab or right"]);
}

#[test]
fn writing_changes_only_what_differs() {
    let text = "\
# Mine
[font]
size = 13 # just right
other = \"kept\"

[elsewhere]
key = 1
";
    let mut document: DocumentMut = text.parse().unwrap();
    Settings::default().write(&mut document);
    assert_eq!(document.to_string(), text);

    let settings = Settings {
        font_family: Some("Hack".into()),
        font_size: 15.0,
        opacity: 0.85,
        ..Settings::default()
    };
    settings.write(&mut document);
    let written = document.to_string();
    for kept in [
        "# Mine",
        "size = 15 # just right",
        "other = \"kept\"",
        "key = 1",
    ] {
        assert!(written.contains(kept), "{written}");
    }
    assert!(written.contains("opacity = 0.85\n"), "{written}");
    assert!(!written.contains("blur"), "{written}");
    assert_eq!(Settings::read(&document), (settings, Vec::new()));

    // Going back to the default font leaves no name behind.
    Settings::default().write(&mut document);
    assert!(!document.to_string().contains("Hack"));
}

#[test]
fn the_file_to_start_from_changes_nothing() {
    assert_eq!(read(TEMPLATE), (Settings::default(), Vec::new()));
    let suggested = TEMPLATE.replace("\n# ", "\n");
    let (settings, problems) = read(&suggested);
    assert!(problems.is_empty(), "{problems:?}");
    assert!(settings.blur && settings.opacity < 1.0 && settings.font_family.is_some());
}

#[test]
fn text_size_has_limits() {
    let mut settings = Settings::default();
    settings.resize_text(1.0);
    assert_eq!(settings.font_size, 14.0);
    settings.resize_text(1000.0);
    assert_eq!(settings.font_size, 40.0);
    settings.resize_text(-1000.0);
    assert_eq!(settings.font_size, 6.0);
    for _ in 0..3 {
        settings.space_lines(0.1);
    }
    assert_eq!(settings.line_height, 1.3);
    settings.space_lines(-9.0);
    assert_eq!(settings.line_height, 0.8);
}

#[gpui::test]
fn changes_are_kept_in_the_file(cx: &mut TestAppContext) {
    let file = File::new("kept");
    cx.update(|cx| {
        load(file.0.clone(), cx);
        assert_eq!(current(cx), Settings::default());
        change(cx, |settings| settings.opacity = 0.5);
        assert!(!file.0.exists());
        save(cx);
        assert_eq!(file.read().trim(), "[background]\nopacity = 0.5");
        // Our own writing isn't an edit.
        change(cx, |settings| settings.blur = true);
        reload_if_edited(cx);
        assert!(current(cx).blur);
    });
}

#[gpui::test]
fn edits_to_the_file_are_noticed(cx: &mut TestAppContext) {
    let file = File::new("edited");
    cx.update(|cx| {
        load(file.0.clone(), cx);
        file.write("[font]\nsize = 20");
        reload_if_edited(cx);
        assert_eq!(font_size(cx), px(20.0));
        fs::remove_file(&file.0).unwrap();
        reload_if_edited(cx);
        assert_eq!(current(cx), Settings::default());
    });
}

#[gpui::test]
fn a_file_that_makes_no_sense_is_left_alone(cx: &mut TestAppContext) {
    let file = File::new("broken");
    file.write("[font]\nsize = 20");
    cx.update(|cx| {
        load(file.0.clone(), cx);
        file.write("[font\nsize = 21 and then some");
        reload_if_edited(cx);
        assert_eq!(font_size(cx), px(20.0));
        assert_eq!(problems(cx).len(), 1);
        change(cx, |settings| settings.resize_text(1.0));
        save(cx);
        assert_eq!(file.read(), "[font\nsize = 21 and then some");
        // Once it is fixed it counts again.
        file.write("[font]\nsize = 22");
        reload_if_edited(cx);
        assert_eq!((font_size(cx), problems(cx).len()), (px(22.0), 0));
    });
}

#[gpui::test]
fn a_font_that_is_missing_falls_back(cx: &mut TestAppContext) {
    let file = File::new("font");
    file.write("[font]\nfamily = \"No Such Font\"");
    cx.update(|cx| {
        load(file.0.clone(), cx);
        assert_eq!(font(cx).family, SharedString::from(DEFAULT_FONT));
        assert_eq!(problems(cx), ["The font “No Such Font” is not installed"]);
        // It stays chosen, in case it is installed later.
        assert_eq!(current(cx).font_family.as_deref(), Some("No Such Font"));
        change(cx, |settings| settings.font_family = None);
        assert!(problems(cx).is_empty());
    });
}

#[cfg(unix)]
#[gpui::test]
fn a_link_to_the_file_stays_a_link(cx: &mut TestAppContext) {
    let file = File::new("link");
    file.write("");
    let real = file.0.with_file_name("real.toml");
    fs::rename(&file.0, &real).unwrap();
    std::os::unix::fs::symlink(&real, &file.0).unwrap();
    cx.update(|cx| {
        load(file.0.clone(), cx);
        change(cx, |settings| settings.blur = true);
        save(cx);
    });
    assert!(file.0.is_symlink());
    assert!(fs::read_to_string(&real).unwrap().contains("blur = true"));
}

#[test]
fn only_a_see_through_window_asks_for_more() {
    let mut settings = Settings {
        blur: true,
        ..Settings::default()
    };
    assert_ne!(settings.appearance(), WindowBackgroundAppearance::Blurred);
    settings.opacity = 0.9;
    assert_eq!(settings.appearance(), WindowBackgroundAppearance::Blurred);
    settings.blur = false;
    assert_eq!(
        settings.appearance(),
        WindowBackgroundAppearance::Transparent
    );
}
