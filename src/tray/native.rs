use super::{Dispatcher, Entry, Event};
use std::collections::HashMap;
use tray_icon::{
    TrayIcon, TrayIconBuilder,
    menu::{
        CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuId, MenuItem, MenuItemKind,
        PredefinedMenuItem, Submenu,
    },
};

pub(super) struct Icon {
    _icon: TrayIcon,
    menu: Menu,
}

fn populate(
    entries: &[Entry],
    append: &dyn Fn(&dyn IsMenuItem) -> tray_icon::menu::Result<()>,
    actions: &mut HashMap<MenuId, Event>,
) -> tray_icon::menu::Result<()> {
    for entry in entries {
        match entry {
            Entry::Item(label, event, checked) => {
                let item: Box<dyn IsMenuItem> = match checked {
                    Some(value) => Box::new(CheckMenuItem::new(label, true, *value, None)),
                    None => Box::new(MenuItem::new(label, true, None)),
                };
                actions.insert(item.id().clone(), *event);
                append(item.as_ref())?;
            }
            Entry::Submenu(label, children) => {
                let sub = Submenu::new(label, true);
                populate(children, &|item| sub.append(item), actions)?;
                append(&sub)?;
            }
            Entry::Separator => append(&PredefinedMenuItem::separator())?,
        }
    }
    Ok(())
}

fn refresh(items: Vec<MenuItemKind>, entries: &[Entry]) {
    for (item, entry) in items.into_iter().zip(entries) {
        match (item, entry) {
            (MenuItemKind::MenuItem(item), Entry::Item(label, _, None)) => item.set_text(label),
            (MenuItemKind::Check(item), Entry::Item(label, _, Some(value))) => {
                item.set_text(label);
                item.set_checked(*value);
            }
            (MenuItemKind::Submenu(item), Entry::Submenu(label, children)) => {
                item.set_text(label);
                refresh(item.items(), children);
            }
            _ => {}
        }
    }
}

impl Icon {
    pub(super) fn new(
        entries: &[Entry],
        dispatcher: Dispatcher,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let menu = Menu::new();
        let mut actions = HashMap::new();
        populate(entries, &|item| menu.append(item), &mut actions)?;
        #[cfg(windows)]
        let image = tray_icon::Icon::from_resource(1, Some((32, 32)))?;
        #[cfg(target_os = "macos")]
        let image = {
            let image = cpui::Bitmap::from_png(include_bytes!("../../assets/MenuBar.png"))?;
            let (width, height) = image.size();
            tray_icon::Icon::from_rgba(image.rgba().to_vec(), width, height)?
        };
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu.clone()))
            .with_tooltip("Zankyo")
            .with_icon(image)
            .with_icon_as_template(true)
            .with_menu_on_left_click(cfg!(target_os = "macos"))
            .build()?;

        let tx = dispatcher.clone();
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            if let Some(action) = actions.get(event.id()) {
                tx.send(*action);
            }
        }));
        #[cfg(windows)]
        {
            use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};
            TrayIconEvent::set_event_handler(Some(move |event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    dispatcher.send(Event::Show);
                }
            }));
        }
        Ok(Self { _icon: icon, menu })
    }
    pub(super) fn update(&self, entries: &[Entry]) {
        refresh(self.menu.items(), entries);
    }
}
