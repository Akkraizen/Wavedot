#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod audio;
mod badge;
mod core;
mod covers;
mod data;
#[cfg(any(target_os = "windows", test))]
mod frame;
mod icons;
mod page;
mod player;
mod screens;
mod sheets;
mod shelf;
mod station;
mod stream;
mod theme;
mod tracks;
mod words;

#[allow(clippy::all)]
mod ui {
    slint::include_modules!();
}

use crate::core::{with_core, Core, FOLDER};
use sheets::Sheet;
use slint::{CloseRequestResponse, ComponentHandle, Global, Timer, TimerMode};
use std::{path::PathBuf, time::Duration};

const APP_ID: &str = "space.wavedot.riir";

fn connect(window: &ui::App) {
    shelf::connect(window);
    ui::Icons::get(window).on_path(|name| icons::path(&name).into());
    ui::Covers::get(window).on_get(|key, _| covers::get(&key));
    ui::Words::get(window).on_get(|key, _| words::tr(&key).into());
    ui::Bridge::get(window).on_act(|id, op, value| with_core(|core| core.act(id, &op, &value)));

    window.on_dismiss(|| with_core(Core::close_sheet));
    window.on_dismiss_picker(|| with_core(|core| core.picker = None));
    window.on_back(|| with_core(Core::back));
    window.on_relayout(|| with_core(|_| {}));
    window.on_scheme_changed(|| {
        with_core(|_core| {
            #[cfg(target_os = "windows")]
            _core.frame.reset();
        })
    });

    let player = ui::Player::get(window);
    player.on_toggle(|| with_core(Core::toggle));
    player.on_next(|| with_core(|core| core.advance(false)));
    player.on_previous(|| with_core(Core::previous));
    player.on_seek(|value| with_core(|core| core.seek(core.play.duration * value as f64)));
    player.on_shuffle(|| with_core(|core| core.change(serde_json::json!({"op": "shuffle"}))));
    player.on_cycle(|| with_core(|core| core.change(serde_json::json!({"op": "repeat"}))));
    player.on_louder(|value| with_core(|core| core.set_volume(value)));
    player.on_mute(|| with_core(Core::mute));
    player.on_like(|| with_core(Core::like_current));
    player.on_more(|| {
        with_core(|core| {
            if let Some(track) = core.current().cloned() {
                core.open(Sheet::Menu(track));
            }
        })
    });
    player.on_queue(|| with_core(|core| core.open(Sheet::Queue)));
    player.on_now(|| {
        with_core(|core| {
            if core.current().is_some() {
                core.open(Sheet::Now);
            } else {
                core.go(core::Route::Library);
            }
        })
    });
    player.on_artist_page(|| {
        with_core(|core| {
            if let Some(track) = core.current().cloned() {
                core.open_artist(&track);
            }
        })
    });
    player.on_sleep(|| with_core(|core| core.open(Sheet::Sleep)));
}

fn tray(window: &ui::App) -> Option<ui::Tray> {
    let tray = ui::Tray::new().ok()?;
    if let Some(picture) = badge::tray() {
        tray.set_picture(picture);
    }
    let weak = window.as_weak();
    tray.on_show_window(move || {
        if let Some(window) = weak.upgrade() {
            let _ = window.show();
            window.window().set_minimized(false);
        }
    });
    tray.on_previous(|| with_core(Core::previous));
    tray.on_toggle(|| with_core(Core::toggle));
    tray.on_next(|| with_core(|core| core.advance(false)));
    tray.on_quit(|| {
        let _ = slint::quit_event_loop();
    });
    tray.show().ok()?;
    Some(tray)
}

fn main() -> anyhow::Result<()> {
    let root = dirs::data_local_dir()
        .ok_or_else(|| anyhow::anyhow!("No local data directory"))?
        .join(APP_ID);
    let folder = std::env::args_os().nth(1).map(PathBuf::from);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let _guard = runtime.enter();
    let plugins = wavedot_bundle::plugins();
    let base = runtime.block_on(wavedot_host::start(root.clone(), plugins))?;
    let client = reqwest::Client::builder().no_proxy().build()?;
    covers::start(&base, client.clone(), runtime.handle().clone());

    let window = ui::App::new()?;
    connect(&window);
    let mut core = Core::new(
        window.clone_strong(),
        client,
        runtime.handle().clone(),
        base,
        root.join("music"),
    );
    core.tray = tray(&window);
    let hides = core.tray.is_some() && cfg!(any(target_os = "windows", target_os = "macos"));
    window.window().on_close_requested(move || {
        if !hides {
            let _ = slint::quit_event_loop();
        }
        CloseRequestResponse::HideWindow
    });
    if let Some(folder) = folder {
        core.scan(std::path::absolute(folder)?, FOLDER);
    }
    core.refresh(|_| {});
    core::install(core);

    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_millis(60), || {
        core::with_quiet(Core::tick)
    });
    window.show()?;
    slint::run_event_loop_until_quit()?;
    core::remove();
    Ok(())
}
