//! The View menu's All, Unread and Saved items. The main window's UI owns the
//! filter; the menu requests a change and shows the current option.

use serde::{Deserialize, Serialize};
use tauri::{
    Runtime,
    menu::{CheckMenuItem, MenuItemKind},
};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub(crate) enum CollectionFilter {
    Unread,
    Saved,
    #[default]
    All,
}

const ITEMS: [(&str, &str, CollectionFilter); 3] = [
    ("collection_filter_all", "All", CollectionFilter::All),
    (
        "collection_filter_unread",
        "Unread",
        CollectionFilter::Unread,
    ),
    ("collection_filter_saved", "Saved", CollectionFilter::Saved),
];

pub(crate) fn selection(id: &str) -> Option<CollectionFilter> {
    ITEMS
        .iter()
        .find_map(|(item, _, value)| (*item == id).then_some(*value))
}

pub(crate) fn build<R: Runtime>(app: &tauri::AppHandle<R>) -> tauri::Result<[CheckMenuItem<R>; 3]> {
    let item = |(id, label, value): (&str, &str, CollectionFilter)| {
        CheckMenuItem::with_id(
            app,
            id,
            label,
            true,
            value == CollectionFilter::default(),
            None::<&str>,
        )
    };
    let [all, unread, saved] = ITEMS;
    Ok([item(all)?, item(unread)?, item(saved)?])
}

pub(crate) fn update<R: Runtime>(app: &tauri::AppHandle<R>, selected: CollectionFilter) {
    let Some(menu) = app.menu() else { return };
    let Some(MenuItemKind::Submenu(view)) = menu.get("view_menu") else {
        return;
    };
    for (id, _, value) in ITEMS {
        if let Some(MenuItemKind::Check(item)) = view.get(id) {
            item.set_checked(value == selected).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_items_map_to_the_values_the_ui_uses() {
        for (id, value) in [
            ("collection_filter_unread", "unread"),
            ("collection_filter_saved", "saved"),
            ("collection_filter_all", "all"),
        ] {
            assert_eq!(
                serde_json::to_value(selection(id).unwrap()).unwrap(),
                serde_json::json!(value)
            );
        }
        assert_eq!(CollectionFilter::default(), CollectionFilter::All);
        assert_eq!(selection("show_sidebar"), None);
        assert!(serde_json::from_str::<CollectionFilter>("\"invalid\"").is_err());
    }
}
