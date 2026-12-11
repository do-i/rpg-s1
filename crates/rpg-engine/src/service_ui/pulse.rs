//! The slow gold pulse that marks which shop or core-exchange panel has the player's input.

use bevy::prelude::*;

use super::{ServicePage, ServiceUiState, ShopFocus, core_shop::CoreFocus};

/// A shop panel that can hold input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ShopPanel {
    Mode,
    Category,
    Items,
    Detail,
    /// The review-purchase dialog.
    Confirm,
}

/// A core-exchange panel that can hold input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum CorePanel {
    List,
    Exchange,
    Quantity,
    /// The review dialog.
    Review,
}

/// On a shop node whose frame pulses while `panel` has input; `rest` is its frame when it does not.
#[derive(Component)]
pub(super) struct ShopPanelTag {
    pub(super) panel: ShopPanel,
    pub(super) rest: Color,
}

/// On a core-exchange node whose frame pulses while `panel` has input.
#[derive(Component)]
pub(super) struct CorePanelTag {
    pub(super) panel: CorePanel,
    pub(super) rest: Color,
}

/// The shop panel with input, or `None` when no item shop page is open.
pub(super) fn shop_panel_focused(state: &ServiceUiState) -> Option<ShopPanel> {
    match state.page? {
        ServicePage::Buy | ServicePage::Sell => Some(match state.shop_focus {
            ShopFocus::Mode => ShopPanel::Mode,
            ShopFocus::Category => ShopPanel::Category,
            ShopFocus::Items => ShopPanel::Items,
            ShopFocus::Detail => ShopPanel::Detail,
        }),
        ServicePage::ShopConfirm => Some(ShopPanel::Confirm),
        _ => None,
    }
}

/// The core-exchange panel with input, or `None` when the exchange is not open.
pub(super) fn core_panel_focused(state: &ServiceUiState) -> Option<CorePanel> {
    match state.page? {
        ServicePage::MagicCore => Some(match state.core_shop.focus {
            CoreFocus::Items => CorePanel::List,
            CoreFocus::Exchange => CorePanel::Exchange,
            CoreFocus::Quantity => CorePanel::Quantity,
        }),
        ServicePage::CoreConfirm => Some(CorePanel::Review),
        _ => None,
    }
}

fn set_frame(
    on: bool,
    pulse: Color,
    rest: Color,
    border: &mut BorderColor,
    outline: Option<Mut<Outline>>,
) {
    border.set_all(if on { pulse } else { rest });
    if let Some(mut outline) = outline {
        outline.color = if on { pulse } else { Color::NONE };
    }
}

pub(super) fn pulse_shop_panel_frames(
    state: Res<ServiceUiState>,
    time: Res<Time>,
    mut frames: Query<(&ShopPanelTag, &mut BorderColor, Option<&mut Outline>)>,
) {
    let focused = shop_panel_focused(&state);
    for (tag, mut border, outline) in &mut frames {
        let pulse = crate::menu_chrome::pulsing_border(time.elapsed_secs(), tag.rest);
        set_frame(
            focused == Some(tag.panel),
            pulse,
            tag.rest,
            &mut border,
            outline,
        );
    }
}

pub(super) fn pulse_core_panel_frames(
    state: Res<ServiceUiState>,
    time: Res<Time>,
    mut frames: Query<(&CorePanelTag, &mut BorderColor, Option<&mut Outline>)>,
) {
    let focused = core_panel_focused(&state);
    for (tag, mut border, outline) in &mut frames {
        let pulse = crate::menu_chrome::pulsing_border(time.elapsed_secs(), tag.rest);
        set_frame(
            focused == Some(tag.panel),
            pulse,
            tag.rest,
            &mut border,
            outline,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario_dialogue::DialogueShopKind;
    use crate::service_ui::ServiceRequest;

    #[test]
    fn shop_panel_follows_focus_and_confirm() {
        let mut state = ServiceUiState::default();
        assert_eq!(shop_panel_focused(&state), None, "closed");
        state.open(ServiceRequest::Shop(DialogueShopKind::Item), None);
        for (focus, want) in [
            (ShopFocus::Mode, ShopPanel::Mode),
            (ShopFocus::Category, ShopPanel::Category),
            (ShopFocus::Items, ShopPanel::Items),
            (ShopFocus::Detail, ShopPanel::Detail),
        ] {
            state.shop_focus = focus;
            assert_eq!(shop_panel_focused(&state), Some(want), "{focus:?}");
        }
        state.page = Some(ServicePage::ShopConfirm);
        assert_eq!(shop_panel_focused(&state), Some(ShopPanel::Confirm));
        state.page = Some(ServicePage::Inn);
        assert_eq!(shop_panel_focused(&state), None, "other service");
    }

    #[test]
    fn core_panel_follows_focus_and_review() {
        let mut state = ServiceUiState::default();
        assert_eq!(core_panel_focused(&state), None, "closed");
        state.open(ServiceRequest::Shop(DialogueShopKind::MagicCore), None);
        for (focus, want) in [
            (CoreFocus::Items, CorePanel::List),
            (CoreFocus::Exchange, CorePanel::Exchange),
            (CoreFocus::Quantity, CorePanel::Quantity),
        ] {
            state.core_shop.focus = focus;
            assert_eq!(core_panel_focused(&state), Some(want), "{focus:?}");
        }
        state.page = Some(ServicePage::CoreConfirm);
        assert_eq!(core_panel_focused(&state), Some(CorePanel::Review));
        state.page = Some(ServicePage::Buy);
        assert_eq!(core_panel_focused(&state), None, "other service");
    }
}
