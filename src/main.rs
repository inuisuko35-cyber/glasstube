#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod http;
mod player;
mod store;
mod ui;
mod yt;

use std::sync::Arc;

use gpui::*;
use gpui_component::Root;

fn main() {
    // ネットワーク用の tokio を先に起動
    let _ = yt::runtime();
    let app = gpui_platform::application();
    app.run(|cx: &mut App| {
        gpui_component::init(cx);
        gpui_component::Theme::change(gpui_component::ThemeMode::Dark, None, cx);
        cx.set_http_client(Arc::new(http::ThumbClient::new()));
        let bounds = Bounds::centered(None, size(px(1180.), px(760.)), cx);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions { title: Some("glasstube".into()), ..Default::default() }),
            window_min_size: Some(size(px(720.), px(480.))),
            app_id: Some("glasstube".into()),
            ..Default::default()
        };
        cx.open_window(opts, |window, cx| {
            let view = cx.new(|cx| ui::App::new(window, cx));
            cx.new(|cx| Root::new(view, window, cx))
        })
        .expect("window");
        cx.activate(true);
    });
}
