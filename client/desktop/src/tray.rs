use tao::event_loop::EventLoopProxy;
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
};

pub type Labels = [String; 5];

#[derive(Debug, PartialEq)]
pub enum Action {
    Labels(Labels),
    Show,
    Hide,
    ToggleWindow,
    Playback(&'static str),
    Quit,
}

pub fn close_action(has_tray: bool) -> Action {
    if has_tray {
        Action::Hide
    } else {
        Action::Quit
    }
}

fn menu_action(id: &str) -> Option<Action> {
    Some(match id {
        "show" => Action::Show,
        "previous" => Action::Playback("if (current()) run(prev)"),
        "toggle" => Action::Playback("if (current()) run(toggle)"),
        "next" => Action::Playback("if (current()) run(next)"),
        "quit" => Action::Quit,
        _ => return None,
    })
}

pub fn listen(proxy: EventLoopProxy<Action>) {
    let menu_proxy = proxy.clone();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        if let Some(action) = menu_action(event.id.as_ref()) {
            let _ = menu_proxy.send_event(action);
        }
    }));
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            let _ = proxy.send_event(Action::ToggleWindow);
        }
    }));
}

fn icon() -> anyhow::Result<Icon> {
    let image =
        image::load_from_memory(include_bytes!("../../android/res/drawable-nodpi/icon.png"))?
            .thumbnail(32, 32)
            .into_rgba8();
    let (width, height) = image.dimensions();
    Ok(Icon::from_rgba(image.into_raw(), width, height)?)
}

pub struct Tray {
    _icon: TrayIcon,
    items: [MenuItem; 5],
}

impl Tray {
    pub fn new(labels: Labels) -> anyhow::Result<Self> {
        let ids = ["show", "previous", "toggle", "next", "quit"];
        let items = std::array::from_fn(|i| MenuItem::with_id(ids[i], &labels[i], true, None));
        let menu = Menu::with_items(&[
            &items[0],
            &PredefinedMenuItem::separator(),
            &items[1],
            &items[2],
            &items[3],
            &PredefinedMenuItem::separator(),
            &items[4],
        ])?;
        let builder = TrayIconBuilder::new()
            .with_id("wavedot")
            .with_icon(icon()?)
            .with_tooltip("Wavedot")
            .with_menu_on_left_click(false)
            .with_menu(Box::new(menu));
        #[cfg(target_os = "linux")]
        let builder = builder.with_title("Wavedot");
        Ok(Self {
            _icon: builder.build()?,
            items,
        })
    }

    pub fn localize(&self, labels: Labels) {
        for (item, label) in self.items.iter().zip(labels) {
            item.set_text(label);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_requires_a_working_tray_to_stay_running() {
        assert_eq!(close_action(false), Action::Quit);
        assert_eq!(close_action(true), Action::Hide);
        assert_eq!(menu_action("quit"), Some(Action::Quit));
        assert_eq!(menu_action("show"), Some(Action::Show));
    }

    #[test]
    fn only_known_transport_items_trigger_playback() {
        for id in ["previous", "toggle", "next"] {
            assert!(matches!(menu_action(id), Some(Action::Playback(_))));
        }
        assert_eq!(menu_action("other"), None);
    }
}
