//! A field that drops a list, in the colors of the menus.

use crate::theme;
use iced::widget::pick_list::PickList;
use std::borrow::Borrow;

/// The pick list of `iced`, whose dropped list marks what is under the pointer as the menus do.
pub fn pick_list<'a, T, L, V, Message>(
    options: L,
    selected: Option<V>,
    on_selected: impl Fn(T) -> Message + 'a,
) -> PickList<'a, T, L, V, Message>
where
    T: ToString + PartialEq + Clone + 'a,
    L: Borrow<[T]> + 'a,
    V: Borrow<T> + 'a,
    Message: Clone,
{
    iced::widget::pick_list(options, selected, on_selected).menu_style(theme::dropdown)
}
