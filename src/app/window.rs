//! Opening windows.

use gpui::{
    App, Bounds, Pixels, Point, Size, TitlebarOptions, WindowBounds, WindowDecorations,
    WindowOptions, point, prelude::*, px, size,
};

use crate::element::{cell_size, view_size};
use crate::restore::WindowState;
use crate::session::SessionOptions;
use crate::settings;
use crate::title_bar::{self, ButtonSource};
use crate::window_frame::WindowFrame;
use crate::workspace::Workspace;

pub(super) const APP_NAME: &str = "Terminal";
/// Desktops group windows by this, and cabbie will match it to treat us as a terminal.
pub const APP_ID: &str = "org.escapefromny.Terminal";

const MIN_SIZE: Size<Pixels> = Size {
    width: px(320.0),
    height: px(200.0),
};

/// How far a new window is from the one it was opened from, down and to the right.
const STEP: Pixels = px(26.0);

/// How large to open a window, not counting any shadow.
pub fn window_size(cx: &App) -> Size<Pixels> {
    let settings = settings::current(cx);
    if !settings.custom_size {
        return size(px(960.0), px(620.0));
    }
    let view = view_size(settings.columns, settings.rows, cell_size(cx));
    let wanted = size(view.width, view.height + title_bar::HEIGHT);
    let least = MIN_SIZE.max(&wanted);
    match cx.primary_display() {
        Some(display) => least.min(&display.bounds().size),
        None => least,
    }
}

/// Where to put a new window so that it doesn't hide the one it was opened from, or `None` if that
/// would take it off the screen.
fn beside(
    origin: Point<Pixels>,
    size: Size<Pixels>,
    screen: Bounds<Pixels>,
) -> Option<Bounds<Pixels>> {
    let bounds = Bounds::new(origin + point(STEP, STEP), size);
    let fits = screen.contains(&bounds.origin)
        && bounds.right() <= screen.right()
        && bounds.bottom() <= screen.bottom();
    fits.then_some(bounds)
}

/// Where a window goes. Desktops other than the Mac find a place for it themselves.
pub(crate) enum Place {
    Middle,
    /// Next to the window it was asked for in, which is here.
    Beside(Point<Pixels>),
    /// Where it was before, with what it had in it.
    Again(Box<WindowState>),
}

/// Opens a window with one tab, or with those it had before.
pub(crate) fn open_window(
    session: SessionOptions,
    buttons: ButtonSource,
    place: Place,
    cx: &mut App,
) {
    let surface = WindowFrame::surface_for(window_size(cx));
    let (from, before) = match place {
        Place::Middle => (None, None),
        Place::Beside(from) => (Some(from), None),
        Place::Again(state) => (None, Some(*state)),
    };
    let bounds = from
        .and_then(|from| {
            // Not always the main screen, but the one that window is on.
            let displays = cx.displays().into_iter();
            let mut screens = displays.map(|display| display.bounds());
            let screen = screens.find(|screen| screen.contains(&from))?;
            beside(from, surface, screen)
        })
        .or_else(|| {
            // Unless that screen is gone.
            let bounds = before.as_ref()?.bounds?;
            let displays = cx.displays().into_iter();
            let mut screens = displays.map(|display| display.bounds());
            screens.any(|it| it.intersects(&bounds)).then_some(bounds)
        })
        .unwrap_or_else(|| Bounds::centered(None, surface, cx));
    let opening = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some(APP_NAME.into()),
                appears_transparent: true,
                traffic_light_position: Some(title_bar::system_button_position()),
            }),
            // The tab bar is the title bar, and moves the window itself.
            app_owns_titlebar_drag: true,
            window_decorations: Some(WindowDecorations::Client),
            window_background: settings::current(cx).appearance(),
            app_id: Some(APP_ID.into()),
            window_min_size: Some(MIN_SIZE),
            ..WindowOptions::default()
        },
        move |window, cx| cx.new(|cx| Workspace::opening(session, buttons, before, window, cx)),
    );
    cx.spawn(async move |cx| {
        if let Err(err) = opening.await {
            log::error!("could not open a window: {err:#}");
            cx.update(|cx| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            });
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_window_steps_aside_while_there_is_room() {
        let screen = Bounds::new(point(px(0.0), px(0.0)), size(px(1000.0), px(800.0)));
        let window = size(px(600.0), px(500.0));
        let at = |x: f32, y: f32| beside(point(px(x), px(y)), window, screen);
        assert_eq!(
            at(100.0, 100.0).unwrap().origin,
            point(px(126.0), px(126.0))
        );
        assert_eq!(at(374.0, 274.0).unwrap().size, window);
        assert!(at(375.0, 100.0).is_none());
        assert!(at(100.0, 275.0).is_none());
    }
}
