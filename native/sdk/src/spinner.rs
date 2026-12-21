//! Web's `Spinner`: Lucide's loader-circle (ISC licence, https://lucide.dev; the notice is `native/LICENSE.lucide`)
//! turning once a second, which `animate-spin` keeps doing under reduced motion.

use rune::{Color, El, Icon, LoopSpec, icon};

static LOADER_CIRCLE: Icon = Icon {
    name: "lucide-loader-circle",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M21 12a9 9 0 1 1-6.219-8.56"/></g>"#,
};

pub fn spinner(size: f32, ink: Color) -> El {
    icon(&LOADER_CIRCLE, size)
        .color(ink)
        .looping(LoopSpec::rotation(1.0).fps(30.0).essential(true))
        .role("progressbar")
        .label(rune::labels::label(rune::Label::Loading))
}
