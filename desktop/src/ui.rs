//! Colours, fonts and the size of everything drawn over the game.

use bevy::{prelude::*, window::PrimaryWindow};

pub const INK: Color = Color::srgb(0.169, 0.051, 0.110);
pub const SAND: Color = Color::srgb(1.0, 0.914, 0.812);
pub const TEAL: Color = Color::srgb(0.043, 0.498, 0.502);
pub const GLOW: Color = Color::srgb(0.184, 0.839, 0.816);
pub const RED: Color = Color::srgb(0.827, 0.086, 0.227);
pub const BLUE: Color = Color::srgb(0.122, 0.373, 0.682);

#[derive(Resource)]
pub struct Fonts {
    /// For numbers and headlines.
    head: Handle<Font>,
    body: Handle<Font>,
}

impl Fonts {
    pub fn body(&self, size: f32) -> TextFont {
        TextFont { font: (&self.body).into(), font_size: FontSize::Px(size), ..default() }
    }

    pub fn head(&self, size: f32) -> TextFont {
        TextFont { font: (&self.head).into(), font_size: FontSize::Px(size), ..default() }
    }
}

pub fn load(mut cmd: Commands, mut fonts: ResMut<Assets<Font>>) {
    let mut add = |bytes: &[u8]| fonts.add(Font::from_bytes(bytes.to_vec()));
    cmd.insert_resource(Fonts {
        head: add(include_bytes!("../fonts/BigShouldersDisplay-Black.ttf")),
        body: add(include_bytes!("../fonts/BeVietnamPro-SemiBold.ttf")),
    });
}

/// Everything is laid out for a window 720 high and grows or shrinks with it.
pub fn scale(window: Single<&Window, With<PrimaryWindow>>, mut scale: ResMut<UiScale>) {
    let want = (window.height() / 720.0).min(window.width() / 1060.0).clamp(0.4, 4.0);
    if scale.0 != want {
        scale.0 = want;
    }
}
