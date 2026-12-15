#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    window::WindowBuilder,
};

fn main() -> anyhow::Result<()> {
    let dir = dirs::data_local_dir()
        .ok_or_else(|| anyhow::anyhow!("No local data directory"))?
        .join("space.wavedot.riir");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let base = runtime.block_on(wavedot_host::start(dir, wavedot_bundle::plugins()))?;
    let events = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("Wavedot")
        .with_inner_size(tao::dpi::LogicalSize::new(1220, 820))
        .with_min_inner_size(tao::dpi::LogicalSize::new(380, 550))
        .build(&events)?;
    let page = format!("{base}index.html");
    let builder = wry::WebViewBuilder::new()
        .with_url(&page)
        .with_autoplay(true)
        .with_navigation_handler(move |url| url == page)
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny);
    #[cfg(target_os = "linux")]
    let view = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().unwrap())?
    };
    #[cfg(not(target_os = "linux"))]
    let view = builder.build(&window)?;
    events.run(move |event, _, control| {
        let _keep_alive = (&runtime, &window, &view);
        *control = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *control = ControlFlow::Exit;
        }
    })
}
