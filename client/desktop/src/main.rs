#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod tray;

#[cfg(target_os = "linux")]
use gtk::prelude::*;
#[cfg(target_os = "linux")]
use tao::platform::unix::{EventLoopBuilderExtUnix, EventLoopWindowTargetExtUnix, WindowExtUnix};
use tao::{
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{Window, WindowBuilder},
};
use tray::{Action, Tray};

const APP_ID: &str = "space.wavedot.riir";

fn show(window: &Window) {
    #[cfg(target_os = "linux")]
    window.gtk_window().present();
    #[cfg(not(target_os = "linux"))]
    {
        window.set_visible(true);
        window.set_minimized(false);
        window.set_focus();
    }
}

fn open_browser(url: &str) {
    let url = url.to_owned();
    std::thread::spawn(move || {
        #[cfg(target_os = "windows")]
        let command = ("rundll32.exe", &["url.dll,FileProtocolHandler"][..]);
        #[cfg(target_os = "macos")]
        let command = ("open", &[] as &[&str]);
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let command = ("xdg-open", &[] as &[&str]);
        let _ = std::process::Command::new(command.0)
            .args(command.1)
            .arg(url)
            .status();
    });
}

fn main() -> anyhow::Result<()> {
    let mut builder = EventLoopBuilder::<Action>::with_user_event();
    #[cfg(target_os = "linux")]
    builder.with_app_id(APP_ID);
    let events = builder.build();
    #[cfg(target_os = "linux")]
    if events.gtk_app().is_remote() {
        events.gtk_app().activate();
        if let Some(connection) = events.gtk_app().dbus_connection() {
            connection.flush_sync(gtk::gio::Cancellable::NONE)?;
        }
        return Ok(());
    }
    let dir = dirs::data_local_dir()
        .ok_or_else(|| anyhow::anyhow!("No local data directory"))?
        .join(APP_ID);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let plugins = wavedot_bundle::plugins();
    let verification_urls: Vec<_> = plugins
        .iter()
        .filter_map(|plugin| {
            plugin
                .manifest()
                .device_login
                .map(|login| login.verification_url)
        })
        .collect();
    let base = runtime.block_on(wavedot_host::start(dir, plugins))?;
    let window = WindowBuilder::new()
        .with_title("Wavedot")
        .with_inner_size(tao::dpi::LogicalSize::new(1220, 820))
        .with_min_inner_size(tao::dpi::LogicalSize::new(380, 550))
        .build(&events)?;
    let page = format!("{base}index.html");
    let proxy = events.create_proxy();
    tray::listen(proxy.clone());
    let builder = wry::WebViewBuilder::new()
        .with_url(&page)
        .with_autoplay(true)
        .with_ipc_handler(move |request| {
            if let Ok(labels) = serde_json::from_str(request.body()) {
                let _ = proxy.send_event(Action::Labels(labels));
            }
        })
        .with_navigation_handler(move |url| {
            if url.starts_with("https://") && verification_urls.contains(&url.as_str()) {
                open_browser(&url);
            }
            url == page
        })
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny);
    #[cfg(target_os = "linux")]
    let view = {
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().unwrap())?
    };
    #[cfg(not(target_os = "linux"))]
    let view = builder.build(&window)?;
    let mut tray: Option<Tray> = None;
    events.run(move |event, _, control| {
        let _keep_alive = &runtime;
        *control = ControlFlow::Wait;
        let action = match event {
            Event::NewEvents(StartCause::Init) => Action::Show,
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => tray::close_action(tray.is_some()),
            Event::UserEvent(action) => action,
            _ => return,
        };
        match action {
            Action::Labels(labels) => {
                if let Some(tray) = &tray {
                    tray.localize(labels);
                } else {
                    match Tray::new(labels) {
                        Ok(icon) => tray = Some(icon),
                        Err(error) => eprintln!("System tray unavailable: {error}"),
                    }
                }
            }
            Action::ToggleWindow if window.is_visible() && !window.is_minimized() => {
                window.set_visible(false)
            }
            Action::Show | Action::ToggleWindow => show(&window),
            Action::Hide => window.set_visible(false),
            Action::Playback(script) => {
                let _ = view.evaluate_script(script);
            }
            Action::Quit => *control = ControlFlow::Exit,
        }
    })
}
