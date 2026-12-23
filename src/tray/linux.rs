use super::{Dispatcher, Entry, Event};
use ksni::{
    MenuItem,
    blocking::{Handle, TrayMethods},
    menu::{CheckmarkItem, StandardItem, SubMenu},
};

pub(super) struct Icon {
    handle: Handle<StatusItem>,
    online: bool,
}

impl Icon {
    pub(super) fn new(entries: &[Entry], dispatcher: Dispatcher) -> Result<Self, ksni::Error> {
        let item = StatusItem {
            entries: entries.to_vec(),
            dispatcher,
        };
        Ok(Self {
            handle: item.assume_sni_available(true).spawn()?,
            online: true,
        })
    }

    pub(super) fn set_available(&mut self, online: bool) {
        self.online = online;
    }
    pub(super) fn available(&self) -> bool {
        self.online && !self.handle.is_closed()
    }
    pub(super) fn update(&self, entries: &[Entry]) {
        self.handle.update(|tray| tray.entries = entries.to_vec());
    }
}

struct StatusItem {
    entries: Vec<Entry>,
    dispatcher: Dispatcher,
}

fn items(entries: &[Entry]) -> Vec<MenuItem<StatusItem>> {
    entries
        .iter()
        .map(|entry| match entry {
            Entry::Separator => MenuItem::Separator,
            Entry::Submenu(label, children) => SubMenu {
                label: label.clone(),
                submenu: items(children),
                ..Default::default()
            }
            .into(),
            Entry::Item(label, event, checked) => {
                let event = *event;
                let activate = Box::new(move |tray: &mut StatusItem| tray.dispatcher.send(event));
                match checked {
                    Some(value) => CheckmarkItem {
                        label: label.clone(),
                        checked: *value,
                        activate,
                        ..Default::default()
                    }
                    .into(),
                    None => StandardItem {
                        label: label.clone(),
                        activate,
                        ..Default::default()
                    }
                    .into(),
                }
            }
        })
        .collect()
}

impl ksni::Tray for StatusItem {
    fn watcher_online(&self) {
        self.dispatcher.send(Event::Watcher(true));
    }
    fn watcher_offline(&self, _: ksni::OfflineReason) -> bool {
        self.dispatcher.send(Event::Watcher(false));
        true
    }
    fn id(&self) -> String {
        "zankyo".into()
    }
    fn title(&self) -> String {
        "Zankyo".into()
    }
    fn icon_name(&self) -> String {
        self.id()
    }
    fn activate(&mut self, _: i32, _: i32) {
        self.dispatcher.send(Event::Show);
    }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        items(&self.entries)
    }
}
