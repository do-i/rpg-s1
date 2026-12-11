//! The slow gold pulse that marks which shop, core-exchange, forge or apothecary panel has the player's input.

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

/// A forge panel that can hold input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ForgePanel {
    Types,
    Pieces,
    /// The detail panel, which holds input while the strike is under review.
    Detail,
}

/// An apothecary panel that can hold input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ApothecaryPanel {
    List,
    /// The recipe panel, which holds input while the brew is under review.
    Detail,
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

/// On a forge panel whose frame pulses while `panel` has input.
#[derive(Component)]
pub(super) struct ForgePanelTag {
    pub(super) panel: ForgePanel,
    pub(super) rest: Color,
}

/// On an apothecary panel whose frame pulses while `panel` has input.
#[derive(Component)]
pub(super) struct ApothecaryPanelTag {
    pub(super) panel: ApothecaryPanel,
    pub(super) rest: Color,
}

/// The forge panel with input, or `None` when the forge is not open.
pub(super) fn forge_panel_focused(state: &ServiceUiState) -> Option<ForgePanel> {
    match state.page? {
        ServicePage::Forge if state.forge_in_list => Some(ForgePanel::Pieces),
        ServicePage::Forge => Some(ForgePanel::Types),
        ServicePage::ForgeConfirm => Some(ForgePanel::Detail),
        _ => None,
    }
}

/// The apothecary panel with input, or `None` when the crafting screen is not open.
pub(super) fn apothecary_panel_focused(state: &ServiceUiState) -> Option<ApothecaryPanel> {
    match state.page? {
        ServicePage::Apothecary => Some(ApothecaryPanel::List),
        ServicePage::RecipeDetail => Some(ApothecaryPanel::Detail),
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

pub(super) fn pulse_forge_panel_frames(
    state: Res<ServiceUiState>,
    time: Res<Time>,
    mut frames: Query<(&ForgePanelTag, &mut BorderColor, Option<&mut Outline>)>,
) {
    let focused = forge_panel_focused(&state);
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

pub(super) fn pulse_apothecary_panel_frames(
    state: Res<ServiceUiState>,
    time: Res<Time>,
    mut frames: Query<(&ApothecaryPanelTag, &mut BorderColor, Option<&mut Outline>)>,
) {
    let focused = apothecary_panel_focused(&state);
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

    #[test]
    fn forge_panel_follows_column_and_review() {
        let mut state = ServiceUiState::default();
        assert_eq!(forge_panel_focused(&state), None, "closed");
        state.page = Some(ServicePage::Forge);
        assert_eq!(forge_panel_focused(&state), Some(ForgePanel::Types));
        state.forge_in_list = true;
        assert_eq!(forge_panel_focused(&state), Some(ForgePanel::Pieces));
        state.page = Some(ServicePage::ForgeConfirm);
        assert_eq!(forge_panel_focused(&state), Some(ForgePanel::Detail));
        state.page = Some(ServicePage::Inn);
        assert_eq!(forge_panel_focused(&state), None, "other service");
    }

    #[test]
    fn apothecary_panel_follows_review() {
        let mut state = ServiceUiState::default();
        assert_eq!(apothecary_panel_focused(&state), None, "closed");
        state.page = Some(ServicePage::Apothecary);
        assert_eq!(
            apothecary_panel_focused(&state),
            Some(ApothecaryPanel::List)
        );
        state.page = Some(ServicePage::RecipeDetail);
        assert_eq!(
            apothecary_panel_focused(&state),
            Some(ApothecaryPanel::Detail)
        );
        state.page = Some(ServicePage::Forge);
        assert_eq!(apothecary_panel_focused(&state), None, "other service");
    }
}
