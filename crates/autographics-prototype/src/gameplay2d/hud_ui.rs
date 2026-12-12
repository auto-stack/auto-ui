//! AutoUI/Iced offscreen HUD panel rendering Hotbar, Clock/Gold header,
//! Backpack/Crafting drawer, and Dialogue options via [`SurfaceUi`].

use iced::widget::{button, column, container, row, text};
use iced_wgpu::core::Color;

use crate::host::iced_surface::{SurfaceElement, SurfaceUi};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HudAction {
    SelectHotbar(usize),
    ToggleBackpack,
    CraftSelected,
    SortBackpack,
    Sleep,
    Save,
    ChooseDialogue(usize),
}

/// Declarative in-game 2D HUD compatible with [`crate::host::iced_surface::IcedSurface`].
#[derive(Clone, Debug)]
pub struct Game2dHudUi {
    pub clock_label: String,
    pub weather_label: String,
    pub gold: u64,
    pub selected_hotbar: usize,
    pub hotbar_labels: Vec<String>,
    pub backpack_open: bool,
    pub craft_label: String,
    pub dialogue_speaker: Option<String>,
    pub dialogue_text: Option<String>,
    pub dialogue_choices: Vec<String>,
    pub action_count: u32,
    pub last_action: Option<HudAction>,
}

impl Default for Game2dHudUi {
    fn default() -> Self {
        Self {
            clock_label: "Y1 Spring D01 06:00".into(),
            weather_label: "Sunny".into(),
            gold: 100,
            selected_hotbar: 0,
            hotbar_labels: (1..=12).map(|i| format!("{i}")).collect(),
            backpack_open: false,
            craft_label: "Cooked Rice (1 Rice)".into(),
            dialogue_speaker: None,
            dialogue_text: None,
            dialogue_choices: Vec::new(),
            action_count: 0,
            last_action: None,
        }
    }
}

impl SurfaceUi for Game2dHudUi {
    type Message = HudAction;

    fn view(&self) -> SurfaceElement<'_, Self::Message> {
        let header = row![
            text(format!("{} | {}", self.clock_label, self.weather_label)).size(15),
            text(format!("Gold: {}g", self.gold)).size(15),
            button(text(if self.backpack_open { "Bag [-]" } else { "Bag [+]" }).size(13))
                .on_press(HudAction::ToggleBackpack),
            button(text("Sleep").size(13)).on_press(HudAction::Sleep),
            button(text("Save v2").size(13)).on_press(HudAction::Save),
        ]
        .spacing(10);

        let mut hb = row![].spacing(4);
        for (idx, lbl) in self.hotbar_labels.iter().take(12).enumerate() {
            let marker = if idx == self.selected_hotbar {
                format!("[{lbl}]")
            } else {
                lbl.clone()
            };
            hb = hb.push(button(text(marker).size(12)).on_press(HudAction::SelectHotbar(idx)));
        }

        let mut root = column![header, hb].spacing(8).padding(10);
        if self.backpack_open {
            root = root.push(
                container(
                    row![
                        text(format!("Crafting: {}", self.craft_label)).size(13),
                        button(text("Craft").size(12)).on_press(HudAction::CraftSelected),
                        button(text("Sort").size(12)).on_press(HudAction::SortBackpack),
                    ]
                    .spacing(8),
                )
                .padding(6),
            );
        }

        if let (Some(sp), Some(body)) = (&self.dialogue_speaker, &self.dialogue_text) {
            let mut dlg = column![text(format!("{sp}: {body}")).size(14)].spacing(6);
            let mut crow = row![].spacing(8);
            for (idx, c) in self.dialogue_choices.iter().enumerate() {
                crow = crow.push(button(text(c.as_str()).size(12)).on_press(HudAction::ChooseDialogue(idx)));
            }
            dlg = dlg.push(crow);
            root = root.push(container(dlg).padding(8));
        }

        container(root).into()
    }

    fn update(&mut self, message: Self::Message) {
        self.action_count += 1;
        match &message {
            HudAction::SelectHotbar(idx) => {
                if *idx < 12 {
                    self.selected_hotbar = *idx;
                }
            }
            HudAction::ToggleBackpack => {
                self.backpack_open = !self.backpack_open;
            }
            HudAction::CraftSelected
            | HudAction::SortBackpack
            | HudAction::Sleep
            | HudAction::Save
            | HudAction::ChooseDialogue(_) => {}
        }
        self.last_action = Some(message);
    }

    fn background(&self) -> Color {
        Color::from_rgba(0.08, 0.07, 0.06, 0.85)
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}
