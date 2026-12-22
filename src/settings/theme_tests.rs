use gpui::TestAppContext;

use super::tests::File;
use super::*;
use crate::palette::Rgb;

const MINE: &str = "\
background = \"#101010\"
foreground = \"#f0f0f0\"
accent = \"#ff8800\"
ansi = [
    \"#000000\", \"#800000\", \"#008000\", \"#808000\", \"#000080\", \"#800080\", \"#008080\", \"#c0c0c0\",
    \"#808080\", \"#ff0000\", \"#00ff00\", \"#ffff00\", \"#0000ff\", \"#ff00ff\", \"#00ffff\", \"#ffffff\",
]
";

fn background(cx: &App) -> Rgb {
    palette(cx).background
}

#[gpui::test]
fn the_theme_named_in_the_file_is_used(cx: &mut TestAppContext) {
    let file = File::new("theme");
    file.write("[theme]\nname = \"dracula\"\n[font]\nminimum_contrast = false");
    cx.update(|cx| {
        load(file.0.clone(), cx);
        assert_eq!(background(cx), Rgb::hex(0x282a36));
        assert!(!palette(cx).minimum_contrast);

        change(cx, |settings| settings.theme = "Nord".into());
        save(cx);
        assert_eq!(background(cx), Rgb::hex(0x2e3440));
        assert!(file.read().contains("name = \"Nord\""), "{}", file.read());

        change(cx, |settings| settings.theme = "No Such".into());
        assert_eq!(palette(cx).ansi, Palette::solarized_dark().ansi);
        assert_eq!(problems(cx), ["There is no theme called “No Such”"]);
    });
}

#[gpui::test]
fn following_the_system_keeps_what_is_showing(cx: &mut TestAppContext) {
    let file = File::new("follow");
    // Test windows are light.
    file.write("[theme]\nname = \"GitHub Light\"");
    cx.update(|cx| {
        load(file.0.clone(), cx);
        assert!(!system_is_dark(cx));
        follow_system(cx);
        let settings = current(cx);
        assert!(settings.follow_system);
        assert_eq!(settings.light_theme, "GitHub Light");
        assert_eq!(background(cx), Rgb::hex(0xffffff));
        assert_eq!(settings.theme_for(true), "Solarized Dark");

        change(cx, |settings| {
            settings.light_theme = "Solarized Light".into()
        });
        follow_system(cx);
        assert_eq!(current(cx).theme, "Solarized Light");
        assert_eq!(background(cx), Rgb::hex(0xfdf6e3));
    });
}

#[gpui::test]
fn a_dark_theme_becomes_the_dark_one_when_following(cx: &mut TestAppContext) {
    let file = File::new("follow-dark");
    file.write("[theme]\nname = \"Nord\"");
    cx.update(|cx| {
        load(file.0.clone(), cx);
        follow_system(cx);
        assert_eq!(current(cx).dark_theme, "Nord");
        assert_eq!(background(cx), Rgb::hex(0xfdf6e3), "it is light out");
    });
}

#[gpui::test]
fn the_users_themes_come_and_go_with_their_files(cx: &mut TestAppContext) {
    let file = File::new("own");
    file.write("[theme]\nname = \"Mine\"");
    let folder = file.0.with_file_name("themes");
    let mine = folder.join("Mine.toml");
    cx.update(|cx| {
        load(file.0.clone(), cx);
        assert_eq!(problems(cx).len(), 1);
        fs::create_dir(&folder).unwrap();
        fs::write(&mine, MINE).unwrap();
        fs::write(folder.join("notes.txt"), "not a theme").unwrap();
        reload_if_edited(cx);
        assert_eq!(problems(cx), [""; 0]);
        assert_eq!(background(cx), Rgb::hex(0x101010));
        assert_eq!(themes(cx).len(), 11);

        // One with the name of ours stands in for it.
        fs::write(folder.join("Nord.toml"), MINE).unwrap();
        reload_if_edited(cx);
        assert_eq!(themes(cx).len(), 11);
        let nord = find_theme("Nord", cx).unwrap();
        assert_eq!(nord.palette.background, Rgb::hex(0x101010));

        fs::write(&mine, "background = 3").unwrap();
        reload_if_edited(cx);
        let problems = problems(cx);
        assert!(problems.iter().any(|it| it.contains("“Mine”: ")));
        assert_eq!(themes(cx).len(), 10);
    });
}
