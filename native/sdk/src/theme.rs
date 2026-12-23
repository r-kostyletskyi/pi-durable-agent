//! The Catppuccin theme, copied from `web/src/styles/catppuccin.css` (the four flavours) and
//! `styles.css` (the `--role-*` names and the design tokens). Views name a role, never a palette
//! entry and never a colour; a role that is missing is added here first, as in web.
//!
//! A plain copy: when web's theme changes, change this file by hand.

use std::sync::OnceLock;

use rune::tok::TextStyle;
use rune::{Color, ColorScheme, El, Shadow};
use rune_kit::syntax::{Syntax, SyntaxTheme};
use rune_kit::{
    DialogMetrics, Kit, MenuMetrics, PaletteFocus, PaletteSeed, PopoverMetrics, PopupBackdrop,
    Radius, SegmentedLook,
};

// The palette and roles are copied whole; the ones no view names yet wait for the screens that will.
#[allow(dead_code)]
/// One Catppuccin flavour's 26 colours as `0xRRGGBB`, and the ink its shadows are drawn in.
struct Palette {
    rosewater: u32,
    flamingo: u32,
    pink: u32,
    mauve: u32,
    red: u32,
    maroon: u32,
    peach: u32,
    yellow: u32,
    green: u32,
    teal: u32,
    sky: u32,
    sapphire: u32,
    blue: u32,
    lavender: u32,
    text: u32,
    subtext1: u32,
    subtext0: u32,
    overlay2: u32,
    overlay1: u32,
    overlay0: u32,
    surface2: u32,
    surface1: u32,
    surface0: u32,
    base: u32,
    mantle: u32,
    crust: u32,
    /// Catppuccin has no shadow colour; web names one per flavour: `0xRRGGBB` and its alpha.
    shadow: (u32, f32),
}

const LATTE: Palette = Palette {
    rosewater: 0xdc8a78,
    flamingo: 0xdd7878,
    pink: 0xea76cb,
    mauve: 0x8839ef,
    red: 0xd20f39,
    maroon: 0xe64553,
    peach: 0xfe640b,
    yellow: 0xdf8e1d,
    green: 0x40a02b,
    teal: 0x179299,
    sky: 0x04a5e5,
    sapphire: 0x209fb5,
    blue: 0x1e66f5,
    lavender: 0x7287fd,
    text: 0x4c4f69,
    subtext1: 0x5c5f77,
    subtext0: 0x6c6f85,
    overlay2: 0x7c7f93,
    overlay1: 0x8c8fa1,
    overlay0: 0x9ca0b0,
    surface2: 0xacb0be,
    surface1: 0xbcc0cc,
    surface0: 0xccd0da,
    base: 0xeff1f5,
    mantle: 0xe6e9ef,
    crust: 0xdce0e8,
    shadow: (0x4c4f69, 0.14),
};

const FRAPPE: Palette = Palette {
    rosewater: 0xf2d5cf,
    flamingo: 0xeebebe,
    pink: 0xf4b8e4,
    mauve: 0xca9ee6,
    red: 0xe78284,
    maroon: 0xea999c,
    peach: 0xef9f76,
    yellow: 0xe5c890,
    green: 0xa6d189,
    teal: 0x81c8be,
    sky: 0x99d1db,
    sapphire: 0x85c1dc,
    blue: 0x8caaee,
    lavender: 0xbabbf1,
    text: 0xc6d0f5,
    subtext1: 0xb5bfe2,
    subtext0: 0xa5adce,
    overlay2: 0x949cbb,
    overlay1: 0x838ba7,
    overlay0: 0x737994,
    surface2: 0x626880,
    surface1: 0x51576d,
    surface0: 0x414559,
    base: 0x303446,
    mantle: 0x292c3c,
    crust: 0x232634,
    shadow: (0x232634, 0.45),
};

const MACCHIATO: Palette = Palette {
    rosewater: 0xf4dbd6,
    flamingo: 0xf0c6c6,
    pink: 0xf5bde6,
    mauve: 0xc6a0f6,
    red: 0xed8796,
    maroon: 0xee99a0,
    peach: 0xf5a97f,
    yellow: 0xeed49f,
    green: 0xa6da95,
    teal: 0x8bd5ca,
    sky: 0x91d7e3,
    sapphire: 0x7dc4e4,
    blue: 0x8aadf4,
    lavender: 0xb7bdf8,
    text: 0xcad3f5,
    subtext1: 0xb8c0e0,
    subtext0: 0xa5adcb,
    overlay2: 0x939ab7,
    overlay1: 0x8087a2,
    overlay0: 0x6e738d,
    surface2: 0x5b6078,
    surface1: 0x494d64,
    surface0: 0x363a4f,
    base: 0x24273a,
    mantle: 0x1e2030,
    crust: 0x181926,
    shadow: (0x181926, 0.45),
};

const MOCHA: Palette = Palette {
    rosewater: 0xf5e0dc,
    flamingo: 0xf2cdcd,
    pink: 0xf5c2e7,
    mauve: 0xcba6f7,
    red: 0xf38ba8,
    maroon: 0xeba0ac,
    peach: 0xfab387,
    yellow: 0xf9e2af,
    green: 0xa6e3a1,
    teal: 0x94e2d5,
    sky: 0x89dceb,
    sapphire: 0x74c7ec,
    blue: 0x89b4fa,
    lavender: 0xb4befe,
    text: 0xcdd6f4,
    subtext1: 0xbac2de,
    subtext0: 0xa6adc8,
    overlay2: 0x9399b2,
    overlay1: 0x7f849c,
    overlay0: 0x6c7086,
    surface2: 0x585b70,
    surface1: 0x45475a,
    surface0: 0x313244,
    base: 0x1e1e2e,
    mantle: 0x181825,
    crust: 0x11111b,
    shadow: (0x11111b, 0.45),
};

/// Latte is the one light flavour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Flavour {
    Latte,
    Frappe,
    Macchiato,
    #[default]
    Mocha,
}

impl Flavour {
    pub const ALL: [Self; 4] = [Self::Latte, Self::Frappe, Self::Macchiato, Self::Mocha];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Latte => "latte",
            Self::Frappe => "frappe",
            Self::Macchiato => "macchiato",
            Self::Mocha => "mocha",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|flavour| flavour.name() == name)
    }

    /// Whether the flavour is dark: what Rune's own chrome and rune-kit's styles ask for.
    pub const fn dark(self) -> bool {
        !matches!(self, Self::Latte)
    }

    /// What the window's own chrome (title bar, scroll bars) is told, instead of following the system.
    pub const fn color_scheme(self) -> ColorScheme {
        if self.dark() {
            ColorScheme::Dark
        } else {
            ColorScheme::Light
        }
    }

    const fn palette(self) -> &'static Palette {
        match self {
            Self::Latte => &LATTE,
            Self::Frappe => &FRAPPE,
            Self::Macchiato => &MACCHIATO,
            Self::Mocha => &MOCHA,
        }
    }
}

/// `--role-*` of `styles.css` for one flavour, each mapped to the palette name web maps it to.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub flavour: Flavour,
    pub canvas: Color,
    pub panel: Color,
    pub sunken: Color,
    pub raised: Color,
    pub edge: Color,
    pub edge_soft: Color,
    pub ink: Color,
    pub muted: Color,
    pub faint: Color,
    /// The colour a floating surface's shadow is drawn in.
    pub shadow: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub ok: Color,
    pub warn: Color,
    pub danger: Color,
    pub danger_deep: Color,
    pub info: Color,
    pub spark: Color,
    pub ember: Color,
    pub agent: Color,
    pub tag_red: Color,
    pub tag_peach: Color,
    pub tag_yellow: Color,
    pub tag_green: Color,
    pub tag_teal: Color,
    pub tag_blue: Color,
    pub tag_mauve: Color,
    pub tag_pink: Color,
    pub think_minimal: Color,
    pub think_low: Color,
    pub think_medium: Color,
    pub think_high: Color,
    pub think_xhigh: Color,
    pub think_max: Color,
    pub command_git: Color,
    pub command_package: Color,
    pub command_run: Color,
    pub command_files: Color,
    pub command_read: Color,
    pub command_search: Color,
    pub command_network: Color,
    pub code_keyword: Color,
    pub code_string: Color,
    pub code_comment: Color,
    pub code_constant: Color,
    pub code_parameter: Color,
    pub code_function: Color,
    pub code_punctuation: Color,
    /// A terminal's ANSI sixteen, black to bright white, as `extensions/terminal/web/terminal-theme.ts` names them.
    pub ansi: [Color; 16],
}

impl Theme {
    /// Rune's kit, for the components that take one (`Dialog`, `Menu`, `Button`, `SegmentedControl`, `Switch`, ...),
    /// one per flavour. Its palette is derived from this theme's canvas, ink and accent, so what a component draws
    /// that a view did not colour itself still belongs to the theme; sizes, type and spacing are the kit's own. Only
    /// colours are set from the roles: the scrim, the soft edge, the danger and success tones, text and icon tones,
    /// hover and chosen rows, the surface and edge of menus, popovers and popup lists, the dialog's panel and title and the segmented groove.
    /// Where a view can name a role it does.
    pub fn kit(&self) -> &'static Kit {
        static KITS: [OnceLock<Kit>; 4] = [const { OnceLock::new() }; 4];
        KITS[self.flavour as usize].get_or_init(|| {
            let mut kit = Kit::from_palette_focus(
                PaletteSeed {
                    bg: self.canvas,
                    fg: self.ink,
                    accent: self.accent,
                },
                PaletteFocus::Accent,
            );
            // Square corners, as the app's own surfaces have.
            kit.radius = Radius::square();
            kit.c.scrim = self.sunken.alpha(0.7);
            // The hairline `SplitView` draws between the sidebar and the conversation, and the one of `Menu`
            // separators and scroll bars: the soft edge.
            kit.c.border_muted = self.edge_soft;
            // The kit derives its danger tones from a neutral red, not from the theme: Stop, "Yes, delete" and
            // invalid fields take the danger role.
            kit.c.danger.fg = self.danger;
            kit.c.danger.icon = self.danger;
            kit.c.danger.bg = self.danger.alpha(0.2);
            kit.c.danger.border = self.danger.alpha(0.5);
            // The success tones too: a tree's `+N`, a diff header's count and a copied mark take the ok role.
            kit.c.success.fg = self.ok;
            kit.c.success.icon = self.ok;
            kit.c.success.bg = self.ok.alpha(0.2);
            kit.c.success.border = self.ok.alpha(0.5);
            // Text and icons of every kit component in the roles: ink, then muted for icons, faint for descriptions.
            kit.c.text_base = self.ink;
            kit.c.text_strong = self.ink;
            kit.c.text_muted = self.muted;
            kit.c.text_weak = self.faint;
            kit.c.text_faint = self.faint;
            kit.c.icon_base = self.muted;
            kit.c.icon_muted = self.muted;
            kit.c.icon_faint = self.faint;
            // Under the pointer is half `raised`, as a sidebar row; pressed or chosen is `raised`. A menu's highlighted
            // row is `raised` through `selected_fill` below (web's `data-[highlighted]:bg-raised`).
            kit.c.hover = self.raised.alpha(0.5);
            kit.c.pressed = self.raised;
            // Menus, popovers and popup lists: the panel role with a soft edge (web's `bg-panel border-edge-soft`),
            // a chosen row `raised` and its mark in the accent.
            kit.metrics.popup_backdrop = Some(PopupBackdrop::tinted(0.0, self.panel));
            kit.metrics.popover = Some(PopoverMetrics {
                border_color: Some(self.edge_soft),
                ..PopoverMetrics::kit(&kit)
            });
            kit.metrics.menu = Some(MenuMetrics {
                border_width: 1.0,
                border_color: Some(self.edge_soft),
                selected_fill: Some(self.raised),
                check_color: Some(self.accent),
                ..MenuMetrics::kit(&kit)
            });
            kit.metrics.dialog = Some(DialogMetrics {
                // Web's `DialogTitle`: `text-interface font-medium`.
                title: Some(text::medium(text::INTERFACE)),
                fill: Some(self.panel),
                ..DialogMetrics::kit(&kit)
            });
            kit.metrics.segmented_look = Some(SegmentedLook {
                track_fill: self.sunken,
                indicator_fill: self.raised,
                active_ink: self.ink,
                inactive_ink: self.muted,
                ..SegmentedLook::flat(&kit)
            });
            kit
        })
    }

    /// Web's `color-mix(in lab, panel, hue)` of the diff library (pierre): `hue` makes `dark` of the result in a
    /// dark flavour and `light` in a light one. The mix is in Lab, which keeps the lightness of the panel; a plain
    /// alpha over it would lift it.
    pub fn tinted(&self, hue: Color, dark: f32, light: f32) -> Color {
        lab_mix(
            self.panel,
            hue,
            if self.flavour.dark() { dark } else { light },
        )
    }

    /// The code kinds' colours, mapped as `web/src/lib/highlight.ts` maps them.
    pub fn syntax(&self) -> SyntaxTheme {
        [
            (Syntax::Keyword, self.code_keyword),
            (Syntax::String, self.code_string),
            (Syntax::Comment, self.code_comment),
            (Syntax::Number, self.code_constant),
            (Syntax::Type, self.code_constant),
            (Syntax::Function, self.code_function),
            (Syntax::Parameter, self.code_parameter),
            (Syntax::Attribute, self.code_parameter),
            (Syntax::Punctuation, self.code_punctuation),
            (Syntax::Operator, self.code_punctuation),
            (Syntax::Property, self.ink),
            (Syntax::Variable, self.ink),
            (Syntax::Regex, self.ink),
            (Syntax::Heading, self.ink),
            (Syntax::Link, self.info),
            (Syntax::Inserted, self.ok),
            (Syntax::Deleted, self.danger),
        ]
        .into_iter()
        .fold(
            SyntaxTheme::neutral(self.flavour.dark()),
            |theme, (kind, color)| theme.with(kind, color),
        )
    }

    /// The colours of web's mark: its tile and its pi. The favicon is a picture in Mocha's colours whatever the
    /// flavour, so they are Mocha's `base` and `mauve`, as the roles name them there.
    pub fn logo(&self) -> (Color, Color) {
        let mocha = Theme::new(Flavour::Mocha);
        (mocha.canvas, mocha.accent)
    }

    /// Web's `thinkingText`: one colour per thinking level, so the chip and the picker agree; a level the
    /// theme has no colour for is faint.
    pub fn thinking(&self, level: &str) -> Color {
        self.thinking_color(level).unwrap_or(self.faint)
    }

    /// The level's own colour, if the theme has one: `off` and a level a newer server adds have none.
    pub fn thinking_color(&self, level: &str) -> Option<Color> {
        Some(match level {
            "minimal" => self.think_minimal,
            "low" => self.think_low,
            "medium" => self.think_medium,
            "high" => self.think_high,
            "xhigh" => self.think_xhigh,
            "max" => self.think_max,
            _ => return None,
        })
    }

    /// Web's `shadow-float` under a floating surface: `0 10px 15px -3px` and `0 4px 6px -4px` in the shadow role.
    pub fn float(&self, surface: El) -> El {
        let layer = |y, blur, spread| Shadow {
            x: 0.0,
            y,
            blur,
            spread,
            color: self.shadow,
            inset: false,
        };
        surface
            .box_shadow(layer(10.0, 15.0, -3.0))
            .box_shadow(layer(4.0, 6.0, -4.0))
    }

    pub fn new(flavour: Flavour) -> Self {
        let p = flavour.palette();
        let c = Color::srgb;
        Self {
            flavour,
            canvas: c(p.base),
            panel: c(p.mantle),
            sunken: c(p.crust),
            raised: c(p.surface0),
            edge: c(p.surface1),
            edge_soft: c(p.surface0),
            ink: c(p.text),
            muted: c(p.subtext1),
            faint: c(p.subtext0),
            shadow: c(p.shadow.0).alpha(p.shadow.1),
            accent: c(p.mauve),
            on_accent: c(p.crust),
            ok: c(p.green),
            warn: c(p.yellow),
            danger: c(p.red),
            danger_deep: c(p.maroon),
            info: c(p.blue),
            spark: c(p.pink),
            ember: c(p.peach),
            agent: c(p.teal),
            tag_red: c(p.red),
            tag_peach: c(p.peach),
            tag_yellow: c(p.yellow),
            tag_green: c(p.green),
            tag_teal: c(p.teal),
            tag_blue: c(p.blue),
            tag_mauve: c(p.mauve),
            tag_pink: c(p.pink),
            think_minimal: c(p.teal),
            think_low: c(p.blue),
            think_medium: c(p.sapphire),
            think_high: c(p.mauve),
            think_xhigh: c(p.pink),
            think_max: c(p.flamingo),
            command_git: c(p.peach),
            command_package: c(p.yellow),
            command_run: c(p.green),
            command_files: c(p.blue),
            command_read: c(p.teal),
            command_search: c(p.mauve),
            command_network: c(p.sky),
            code_keyword: c(p.mauve),
            code_string: c(p.green),
            code_comment: c(p.overlay2),
            code_constant: c(p.peach),
            code_parameter: c(p.maroon),
            code_function: c(p.blue),
            code_punctuation: c(p.overlay2),
            ansi: [
                c(p.surface1),
                c(p.red),
                c(p.green),
                c(p.yellow),
                c(p.blue),
                c(p.pink),
                c(p.teal),
                c(p.subtext1),
                c(p.surface2),
                c(p.red),
                c(p.green),
                c(p.yellow),
                c(p.blue),
                c(p.pink),
                c(p.teal),
                c(p.subtext0),
            ],
        }
    }
}

/// CSS's `color-mix(in lab, base, tint share)`: the two in CIE Lab (D50, as CSS defines it), `share` of the way
/// from `base` to `tint`.
fn lab_mix(base: Color, tint: Color, share: f32) -> Color {
    let share = share.clamp(0.0, 1.0);
    // Linear sRGB to XYZ under D50 (Bradford) and back, and D50's white.
    const TO_XYZ: [[f32; 3]; 3] = [
        [0.4360747, 0.3850649, 0.1430804],
        [0.2225045, 0.7168786, 0.0606169],
        [0.0139322, 0.0971045, 0.7141733],
    ];
    const FROM_XYZ: [[f32; 3]; 3] = [
        [3.133_856, -1.616_866_7, -0.490_614_6],
        [-0.978_768_4, 1.916_141_5, 0.033_454],
        [0.071_945_3, -0.228_991_4, 1.405_242_7],
    ];
    const WHITE: [f32; 3] = [0.96422, 1.0, 0.82521];
    const EPSILON: f32 = 216.0 / 24389.0;
    const KAPPA: f32 = 24389.0 / 27.0;
    let apply =
        |m: [[f32; 3]; 3], v: [f32; 3]| m.map(|row| row[0] * v[0] + row[1] * v[1] + row[2] * v[2]);
    let to_lab = |c: Color| {
        let xyz = apply(TO_XYZ, [c.r, c.g, c.b]);
        let [fx, fy, fz] = std::array::from_fn(|i| {
            let t = xyz[i] / WHITE[i];
            if t > EPSILON {
                t.cbrt()
            } else {
                (KAPPA * t + 16.0) / 116.0
            }
        });
        [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
    };
    let [l, a, b] = std::array::from_fn(|i| {
        let (from, to) = (to_lab(base)[i], to_lab(tint)[i]);
        from + (to - from) * share
    });
    let fy = (l + 16.0) / 116.0;
    let f = [a / 500.0 + fy, fy, fy - b / 200.0];
    let xyz: [f32; 3] = std::array::from_fn(|i| {
        let cube = f[i].powi(3);
        WHITE[i]
            * if cube > EPSILON {
                cube
            } else {
                (116.0 * f[i] - 16.0) / KAPPA
            }
    });
    let [r, g, b] = apply(FROM_XYZ, xyz);
    Color { r, g, b, a: 1.0 }
}

/// Type sizes of `styles.css`. Web leaves the line height of the small steps to Tailwind's
/// preflight, which is 1.5 of the size; `subheading` and `heading` name theirs.
pub mod text {
    use super::TextStyle;

    const fn step(size: f32, line_height: f32, weight: f32) -> TextStyle {
        TextStyle {
            line_height,
            ..TextStyle::new(size, weight)
        }
    }

    pub const META: TextStyle = step(12.0, 18.0, 400.0);
    pub const CODE: TextStyle = step(12.0, 18.0, 400.0).mono();
    pub const UI: TextStyle = step(14.0, 21.0, 400.0);
    /// The body text.
    pub const INTERFACE: TextStyle = step(15.0, 22.5, 400.0);
    /// The body text of Markdown, which web sets `leading-relaxed` (1.625 of its size).
    pub const PROSE: TextStyle = step(15.0, 24.375, 400.0);
    pub const SUBHEADING: TextStyle = step(16.0, 24.0, 400.0);
    pub const HEADING: TextStyle = step(18.0, 28.0, 400.0);
    /// A diff's line height.
    pub const LEADING_DIFF: f32 = 20.0;

    /// Web's `tabular-nums`: the digits all as wide as each other, so a ticking clock does not shake.
    pub const fn tabular(style: TextStyle) -> TextStyle {
        TextStyle {
            features: "'tnum' 1",
            ..style
        }
    }

    /// Tailwind's `font-medium` and `font-semibold` on a step.
    pub const fn medium(style: TextStyle) -> TextStyle {
        TextStyle {
            weight: 500.0,
            ..style
        }
    }

    pub const fn semibold(style: TextStyle) -> TextStyle {
        TextStyle {
            weight: 600.0,
            ..style
        }
    }
}

/// Tailwind's `sm` breakpoint: under it a dialog or a sheet fills the window, the status bar drops its right
/// side and a toast is centred.
pub const SM: f32 = 640.0;
/// Tailwind's `lg` breakpoint: from it the session list stays beside the conversation.
pub const LG: f32 = 1024.0;

/// The accent stripe's thickness.
pub const STRIPE: f32 = 3.0;
/// The floor of a pane header.
pub const HEADER: f32 = 45.0;
/// The sidebar's header row: 44 points, with no rule under it.
pub const SIDEBAR_HEADER: f32 = 44.0;
/// Web's `--chat-width` default, 46rem: the transcript's text stays this wide in a wide window.
pub const CHAT_WIDTH: f32 = 736.0;
/// The `wide` choice of the width setting, 72rem.
pub const CHAT_WIDTH_WIDE: f32 = 1152.0;

/// The mono face, JetBrains Mono from `web/src/fonts`, as Rune's `AppSpec::families` names it.
pub const MONO: &str = "JetBrains Mono";
/// The system UI font, web's `font-sans`.
pub const SANS: &str = "system-ui";

pub static MONO_FONTS: [&[u8]; 2] = [
    include_bytes!("../../../web/src/fonts/JetBrainsMono.woff2"),
    include_bytes!("../../../web/src/fonts/JetBrainsMono-Italic.woff2"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn close(got: Color, want: u32) {
        let want = Color::srgb(want);
        for (g, w) in [(got.r, want.r), (got.g, want.g), (got.b, want.b)] {
            assert!((g - w).abs() < 0.001, "{got:?} is not {want:?}");
        }
    }

    #[test]
    fn a_diff_line_is_the_panel_mixed_in_lab_with_its_hue_as_web_s_library_mixes_it() {
        let mocha = Theme::new(Flavour::Mocha);
        // What the web client paints under an added and a removed line on Mocha.
        close(mocha.tinted(mocha.ok, 0.2, 0.12), 0x323b3c);
        close(mocha.tinted(mocha.danger, 0.2, 0.12), 0x3f2d3d);
        // Light flavours mix in less.
        let latte = Theme::new(Flavour::Latte);
        assert_eq!(
            latte.tinted(latte.ok, 0.2, 0.12),
            lab_mix(latte.panel, latte.ok, 0.12)
        );
    }
}
