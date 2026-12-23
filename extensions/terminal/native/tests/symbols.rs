//! A device without a Nerd Font, as iOS is: system fonts off, so only the app's fonts are there. Its own test
//! binary, so the process-wide switch never reaches the unit tests.

use pi_durable_agent_native_sdk::rune::text::{
    TextLayout, TextSystem, resolved_family_of, set_system_fonts,
};
use pi_durable_agent_native_sdk::rune::{Family, TextStyle};

static SYMBOLS: [&[u8]; 1] = [include_bytes!("../../assets/SymbolsNerdFont-Regular.ttf")];

#[test]
fn icons_come_from_the_bundled_symbols_without_a_nerd_font() {
    set_system_fonts(false);
    let mut system = TextSystem::new(&[], ("JetBrains Mono", "JetBrains Mono"));
    pi_durable_agent_native_sdk::rune::text::register_lazy_pua_fonts(&SYMBOLS);
    let style = TextStyle::new(14.5, 300.0).family(Family::Named("JetBrains Mono"));
    let family = |text: &str, system: &mut TextSystem| {
        resolved_family_of(&TextLayout::Single(system.layout_rich(
            text,
            &[],
            style,
            1.0,
            None,
        )))
    };

    // nvim-web-devicons' Lua file, lazygit's branch: BMP and Supplementary PUA-A.
    assert_eq!(
        family("\u{e620}", &mut system).as_deref(),
        Some("Symbols Nerd Font")
    );
    assert_eq!(
        family("\u{f062c}", &mut system).as_deref(),
        Some("Symbols Nerd Font")
    );
}
