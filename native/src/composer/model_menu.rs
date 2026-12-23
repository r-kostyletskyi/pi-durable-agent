//! The model picker (web's `use-model-menu.ts` and `model-menu-dialog.tsx`): which model and thinking level
//! a session answers with, and which ones new sessions start with. What it is doing is one enum, `Picker`,
//! advanced by `step`; what the open dialog holds (its tab, search, mark and level) is `Menu`, whose rules are
//! plain methods. `model_dialog.rs` draws it.

use rune::TextEdit;

use crate::protocol::{DefaultModel, ModelChoice, Models};
use crate::{State, api, protocol};

/// Where the picker is: it opens once the models have come, as web's does, so a slow server never shows an
/// empty dialog.
#[derive(Default)]
pub enum Picker {
    #[default]
    Closed,
    /// The models were asked for; a press meanwhile does nothing.
    Loading,
    Open(Box<Menu>),
}

pub enum Event {
    /// The chip, or `/model`: open when shut, shut when open.
    Toggle,
    /// The models came. `current` is the session's model, `provider/id`.
    Loaded {
        models: Models,
        current: Option<String>,
    },
    /// They did not.
    Failed,
    Close,
}

/// What the screen must do after a step.
#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    Fetch,
}

impl Picker {
    pub fn step(&mut self, event: Event) -> Option<Effect> {
        match event {
            Event::Toggle => match self {
                Self::Closed => {
                    *self = Self::Loading;
                    return Some(Effect::Fetch);
                }
                // A press while the models are on their way does nothing.
                Self::Loading => {}
                Self::Open(_) => *self = Self::Closed,
            },
            Event::Close | Event::Failed => *self = Self::Closed,
            Event::Loaded { models, current } => match self {
                Self::Loading => *self = Self::Open(Box::new(Menu::new(models, current))),
                // Models that arrive for a picker that is open already (after a change in it) replace its
                // lists and nothing else.
                Self::Open(menu) => menu.models = models,
                Self::Closed => {}
            },
        }
        None
    }

    pub fn is_open(&self) -> bool {
        matches!(self, Self::Open(_))
    }

    /// An open picker, for a scene that has no server to ask.
    pub fn opened(models: Models, current: Option<String>) -> Self {
        Self::Open(Box::new(Menu::new(models, current)))
    }

    pub fn menu(&self) -> Option<&Menu> {
        match self {
            Self::Open(menu) => Some(menu),
            _ => None,
        }
    }

    pub fn menu_mut(&mut self) -> Option<&mut Menu> {
        match self {
            Self::Open(menu) => Some(menu),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Scoped,
    All,
}

/// The open dialog. The chosen model is applied by OK; a row press or an arrow key only moves the mark.
pub struct Menu {
    pub models: Models,
    pub tab: Tab,
    pub query: TextEdit,
    /// `provider/id` of the marked row.
    pub chosen: Option<String>,
    /// The thinking level picked in the dialog, until then the session's own.
    pub thinking: Option<String>,
}

impl Menu {
    fn new(models: Models, current: Option<String>) -> Self {
        Self {
            models,
            tab: Tab::default(),
            query: TextEdit::default(),
            chosen: current,
            thinking: None,
        }
    }

    /// The rows of the tab: with nothing scoped yet the tabs still say so, but the list offers the catalogue
    /// rather than nothing.
    pub fn list(&self) -> &[ModelChoice] {
        if self.tab == Tab::All || self.models.scoped.is_empty() {
            &self.models.all
        } else {
            &self.models.scoped
        }
    }

    /// The rows the search lets through: its words in a name, an id or a provider.
    pub fn shown(&self) -> Vec<&ModelChoice> {
        let needle = self.query.text.trim().to_lowercase();
        self.list()
            .iter()
            .filter(|model| {
                needle.is_empty()
                    || model.name.to_lowercase().contains(&needle)
                    || model.id.to_lowercase().contains(&needle)
                    || model.provider.to_lowercase().contains(&needle)
            })
            .collect()
    }

    fn every(&self) -> impl Iterator<Item = &ModelChoice> {
        self.models.scoped.iter().chain(&self.models.all)
    }

    pub fn find(&self, key: &str) -> Option<&ModelChoice> {
        self.every().find(|model| model.key() == key)
    }

    pub fn is_scoped(&self, model: &ModelChoice) -> bool {
        self.models
            .scoped
            .iter()
            .any(|held| held.key() == model.key())
    }

    pub fn picked(&self) -> Option<&ModelChoice> {
        self.chosen.as_deref().and_then(|key| self.find(key))
    }

    /// The levels the dialog offers: the marked model's, else the session's own model's, else none but off.
    pub fn levels(&self, current: Option<&str>) -> Vec<String> {
        self.picked()
            .or_else(|| current.and_then(|key| self.find(key)))
            .map_or_else(|| vec!["off".to_owned()], |model| model.levels.clone())
    }

    /// The level shown selected: the one picked, else the session's, as far as the model has it.
    pub fn thinking_level(&self, current: Option<&str>, level: Option<&str>) -> String {
        let levels = self.levels(current);
        let wanted = self.thinking.as_deref().or(level).unwrap_or("off");
        if levels.iter().any(|held| held == wanted) {
            wanted.to_owned()
        } else {
            levels.first().cloned().unwrap_or_else(|| "off".to_owned())
        }
    }

    /// The marked model, at the shown level, is what new sessions start with already.
    pub fn is_default(&self, current: Option<&str>, level: Option<&str>) -> bool {
        let (
            Some(picked),
            Some(DefaultModel {
                provider,
                model_id,
                thinking_level,
            }),
        ) = (self.picked(), self.models.default.as_ref())
        else {
            return false;
        };
        *provider == picked.provider
            && *model_id == picked.id
            && *thinking_level == self.thinking_level(current, level)
    }

    /// OK has something to do: a model marked that is not the session's, or the level changed.
    pub fn appliable(&self, current: Option<&str>, level: Option<&str>) -> bool {
        self.picked().is_some()
            && (self.chosen.as_deref() != current
                || self.thinking_level(current, level) != level.unwrap_or("off"))
    }

    /// What applying `model` sets: the level asked for, or the first one it has when it lacks that.
    pub fn target(&self, model: &ModelChoice, level: Option<&str>) -> (ModelChoice, String) {
        let wanted = self.thinking.as_deref().or(level).unwrap_or("off");
        let level = if model.levels.iter().any(|held| held == wanted) {
            wanted.to_owned()
        } else {
            model
                .levels
                .first()
                .cloned()
                .unwrap_or_else(|| "off".to_owned())
        };
        (model.clone(), level)
    }

    /// An arrow key: the mark moves one row among those shown and stops at the ends, as `cmdk`'s does. With no
    /// mark among them it lands on the first (down) or the last (up).
    pub fn move_mark(&mut self, down: bool) {
        let keys: Vec<String> = self.shown().iter().map(|model| model.key()).collect();
        let at = self
            .chosen
            .as_ref()
            .and_then(|chosen| keys.iter().position(|key| key == chosen));
        let next = match (at, down) {
            (Some(at), true) => (at + 1).min(keys.len().saturating_sub(1)),
            (Some(at), false) => at.saturating_sub(1),
            (None, true) => 0,
            (None, false) => keys.len().saturating_sub(1),
        };
        if let Some(key) = keys.get(next) {
            self.chosen = Some(key.clone());
        }
    }

    /// Home and End.
    pub fn mark_end(&mut self, last: bool) {
        let keys: Vec<String> = self.shown().iter().map(|model| model.key()).collect();
        let key = if last { keys.last() } else { keys.first() };
        if let Some(key) = key {
            self.chosen = Some(key.clone());
        }
    }
}

/// The session's model and thinking level, from its row.
pub fn current(s: &State) -> (Option<String>, Option<String>) {
    s.current
        .and_then(|id| s.rows.iter().find(|row| row.id == id))
        .map_or((None, None), |row| {
            (row.model.clone(), row.thinking_level.clone())
        })
}

/// The chip, `/model` and the picker's own close: one step, and what it asks for.
pub fn toggle(s: &mut State) {
    if s.picker.step(Event::Toggle) == Some(Effect::Fetch) {
        fetch(s);
    }
}

pub fn close(s: &mut State) {
    s.picker.step(Event::Close);
}

/// Asks for the models, and for them again after a change: the answer replaces the lists.
fn fetch(s: &State) {
    s.models.request(s.servers.clone(), move |servers| {
        api::models(&servers.current())
    });
}

/// The answer to `fetch`; whether anything on screen changed. A refresh that failed says so whether or not the
/// dialog is still there; an opening that failed also leaves the picker shut.
pub fn loaded(s: &mut State, tx: &mut rune::Tx, answer: Result<Models, String>) -> bool {
    let waiting = matches!(s.picker, Picker::Loading);
    match answer {
        Ok(models) => {
            let (current, _) = current(s);
            let showing = s.picker.is_open();
            s.picker.step(Event::Loaded { models, current });
            // A picker that was shut meanwhile has nothing to draw the lists in.
            waiting || showing
        }
        Err(_) => {
            let said = if waiting {
                s.picker.step(Event::Failed);
                "Could not load the models"
            } else {
                "Could not change the models"
            };
            super::notice::say(s, tx, super::notice::Tone::Error, said);
            true
        }
    }
}

/// Adds the model to the scoped list or takes it out, then reads the lists again.
pub fn set_scoped(s: &mut State, model: &ModelChoice, add: bool) {
    let (provider, id) = (model.provider.clone(), model.id.clone());
    s.models.request(s.servers.clone(), move |servers| {
        let server = servers.current();
        api::set_scoped(&server, &provider, &id, add)?;
        api::models(&server)
    });
}

/// Makes the model and level what new sessions start with, then reads the lists again.
pub fn make_default(s: &mut State, model: &ModelChoice, level: &str) {
    let (provider, id, level) = (model.provider.clone(), model.id.clone(), level.to_owned());
    s.models.request(s.servers.clone(), move |servers| {
        let server = servers.current();
        api::set_default(&server, &provider, &id, &level)?;
        api::models(&server)
    });
}

/// OK, Enter and a double press: the session answers with the model and level from now on, and the list of
/// sessions is read again so the chip shows it, as web's `reload` does.
pub fn apply(s: &mut State, model: &ModelChoice, level: &str) {
    if let Some(session) = s.current {
        let (provider, id, level) = (model.provider.clone(), model.id.clone(), level.to_owned());
        s.agent.request(s.servers.clone(), move |servers| {
            let server = servers.current();
            api::set_agent(&server, session, &provider, &id, &level)?;
            api::sessions(&server)
        });
    }
    close(s);
}

/// The answer to `apply`: the rows as the server has them now.
pub fn applied(
    s: &mut State,
    tx: &mut rune::Tx,
    answer: Result<Vec<protocol::SessionSummary>, String>,
) -> bool {
    match answer {
        Ok(sessions) => {
            let rows = s.rows.edit();
            *rows = protocol::with_sessions_event(
                std::mem::take(rows),
                protocol::SessionsEvent::Sessions { sessions },
            );
        }
        Err(_) => super::notice::say(
            s,
            tx,
            super::notice::Tone::Error,
            "Could not change the model",
        ),
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(provider: &str, id: &str, levels: &[&str]) -> ModelChoice {
        ModelChoice {
            provider: provider.into(),
            id: id.into(),
            name: format!("{id} name"),
            context_window: 200_000.0,
            levels: levels.iter().map(|level| (*level).to_owned()).collect(),
        }
    }

    fn models() -> Models {
        let (a, b, c) = (
            model("anthropic", "sonnet", &["off", "low", "high"]),
            model("anthropic", "haiku", &["off"]),
            model("openai", "gpt", &["minimal", "medium"]),
        );
        Models {
            scoped: vec![a.clone()],
            all: vec![a, b, c],
            default: Some(DefaultModel {
                provider: "anthropic".into(),
                model_id: "sonnet".into(),
                thinking_level: "high".into(),
            }),
        }
    }

    fn open(models: Models, current: Option<&str>) -> Picker {
        let mut picker = Picker::default();
        assert_eq!(picker.step(Event::Toggle), Some(Effect::Fetch));
        picker.step(Event::Loaded {
            models,
            current: current.map(str::to_owned),
        });
        picker
    }

    #[test]
    fn the_picker_opens_when_the_models_have_come_and_a_press_while_it_waits_does_nothing() {
        let mut picker = Picker::default();
        assert_eq!(picker.step(Event::Toggle), Some(Effect::Fetch));
        assert!(matches!(picker, Picker::Loading));
        assert_eq!(picker.step(Event::Toggle), None, "a second press meanwhile");
        assert!(matches!(picker, Picker::Loading));
        picker.step(Event::Loaded {
            models: models(),
            current: Some("anthropic/haiku".into()),
        });
        assert!(picker.is_open());
        assert_eq!(
            picker.menu().unwrap().chosen.as_deref(),
            Some("anthropic/haiku")
        );
        assert_eq!(picker.step(Event::Toggle), None);
        assert!(!picker.is_open(), "the chip shuts it again");

        // Models that come for a picker that is shut, or after it failed, open nothing.
        picker.step(Event::Loaded {
            models: models(),
            current: None,
        });
        assert!(matches!(picker, Picker::Closed));
        picker.step(Event::Toggle);
        picker.step(Event::Failed);
        assert!(matches!(picker, Picker::Closed));
    }

    #[test]
    fn a_change_made_in_the_dialog_replaces_its_lists_and_keeps_the_rest() {
        let mut picker = open(models(), Some("anthropic/sonnet"));
        {
            let menu = picker.menu_mut().unwrap();
            menu.tab = Tab::All;
            menu.chosen = Some("openai/gpt".into());
            menu.thinking = Some("medium".into());
        }
        let mut next = models();
        next.scoped
            .push(model("openai", "gpt", &["minimal", "medium"]));
        picker.step(Event::Loaded {
            models: next,
            current: Some("anthropic/sonnet".into()),
        });
        let menu = picker.menu().unwrap();
        assert_eq!(menu.models.scoped.len(), 2);
        assert_eq!(menu.tab, Tab::All);
        assert_eq!(menu.chosen.as_deref(), Some("openai/gpt"));
        assert_eq!(menu.thinking.as_deref(), Some("medium"));
    }

    #[test]
    fn the_scoped_tab_falls_back_to_the_catalogue_when_nothing_is_scoped() {
        let mut m = models();
        let mut picker = open(m.clone(), None);
        assert_eq!(picker.menu().unwrap().list().len(), 1);
        picker.menu_mut().unwrap().tab = Tab::All;
        assert_eq!(picker.menu().unwrap().list().len(), 3);
        m.scoped.clear();
        let picker = open(m, None);
        assert_eq!(
            picker.menu().unwrap().list().len(),
            3,
            "the scoped tab offers the catalogue"
        );
    }

    #[test]
    fn the_search_matches_a_name_an_id_or_a_provider_in_any_case() {
        let mut picker = open(models(), None);
        let menu = picker.menu_mut().unwrap();
        menu.tab = Tab::All;
        let search = |menu: &mut Menu, text: &str| {
            menu.query = TextEdit::new(text);
            menu.shown()
                .iter()
                .map(|model| model.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(search(menu, "  "), ["sonnet", "haiku", "gpt"]);
        assert_eq!(search(menu, "HAI"), ["haiku"]);
        assert_eq!(search(menu, "anthropic"), ["sonnet", "haiku"]);
        assert_eq!(search(menu, "gpt name"), ["gpt"]);
        assert!(search(menu, "nope").is_empty());
    }

    #[test]
    fn the_levels_offered_are_the_marked_models_and_the_one_shown_is_the_wanted_or_its_first() {
        let mut picker = open(models(), Some("anthropic/sonnet"));
        let menu = picker.menu_mut().unwrap();
        let (current, level) = (Some("anthropic/sonnet"), Some("high"));
        assert_eq!(menu.levels(current), ["off", "low", "high"]);
        assert_eq!(menu.thinking_level(current, level), "high");
        // Another model that does not have the level falls to its first.
        menu.chosen = Some("openai/gpt".into());
        assert_eq!(menu.levels(current), ["minimal", "medium"]);
        assert_eq!(menu.thinking_level(current, level), "minimal");
        menu.thinking = Some("medium".into());
        assert_eq!(menu.thinking_level(current, level), "medium");
        // Nothing marked and the session's model unknown: only off.
        menu.chosen = None;
        assert_eq!(menu.levels(None), ["off"]);
        assert_eq!(menu.thinking_level(None, None), "off");
    }

    #[test]
    fn ok_has_something_to_do_only_for_another_model_or_another_level() {
        let mut picker = open(models(), Some("anthropic/sonnet"));
        let menu = picker.menu_mut().unwrap();
        let (current, level) = (Some("anthropic/sonnet"), Some("high"));
        assert!(!menu.appliable(current, level), "nothing changed");
        menu.thinking = Some("low".into());
        assert!(menu.appliable(current, level), "another level");
        menu.thinking = None;
        menu.chosen = Some("anthropic/haiku".into());
        assert!(menu.appliable(current, level), "another model");
        menu.chosen = None;
        assert!(!menu.appliable(current, level), "no model marked");
    }

    #[test]
    fn make_default_is_offered_until_the_marked_model_and_level_are_the_default() {
        let mut picker = open(models(), Some("anthropic/sonnet"));
        let menu = picker.menu_mut().unwrap();
        let current = Some("anthropic/sonnet");
        assert!(menu.is_default(current, Some("high")));
        assert!(!menu.is_default(current, Some("low")), "another level");
        menu.chosen = Some("anthropic/haiku".into());
        assert!(!menu.is_default(current, Some("high")));
        menu.models.default = None;
        menu.chosen = Some("anthropic/sonnet".into());
        assert!(!menu.is_default(current, Some("high")), "no default yet");
    }

    #[test]
    fn applying_a_model_keeps_the_level_asked_for_or_takes_its_first() {
        let picker = open(models(), Some("anthropic/sonnet"));
        let menu = picker.menu().unwrap();
        let gpt = model("openai", "gpt", &["minimal", "medium"]);
        assert_eq!(menu.target(&gpt, Some("medium")).1, "medium");
        assert_eq!(menu.target(&gpt, Some("high")).1, "minimal");
        assert_eq!(menu.target(&model("x", "y", &[]), Some("high")).1, "off");
        assert_eq!(menu.target(&gpt, None).1, "minimal");
    }

    #[test]
    fn the_arrows_move_the_mark_among_the_rows_shown_and_stop_at_the_ends() {
        let mut picker = open(models(), None);
        let menu = picker.menu_mut().unwrap();
        menu.tab = Tab::All;
        let mark = |menu: &Menu| menu.chosen.clone().unwrap();
        menu.move_mark(true);
        assert_eq!(mark(menu), "anthropic/sonnet", "no mark yet: the first");
        menu.move_mark(true);
        menu.move_mark(true);
        menu.move_mark(true);
        assert_eq!(mark(menu), "openai/gpt", "the last stays");
        menu.move_mark(false);
        assert_eq!(mark(menu), "anthropic/haiku");
        menu.mark_end(false);
        assert_eq!(mark(menu), "anthropic/sonnet");
        menu.chosen = None;
        menu.move_mark(false);
        assert_eq!(mark(menu), "openai/gpt", "no mark, up: the last");
        // A mark the search hid lands on the first row that is shown.
        menu.query = TextEdit::new("haiku");
        menu.chosen = Some("openai/gpt".into());
        menu.move_mark(true);
        assert_eq!(mark(menu), "anthropic/haiku");
    }

    #[test]
    fn the_request_bodies_are_what_the_server_reads() {
        assert_eq!(
            api::agent_body(3, "anthropic", "sonnet", "high"),
            serde_json::json!({"session": 3, "model": {"provider": "anthropic", "modelId": "sonnet"}, "thinkingLevel": "high"})
        );
        assert_eq!(
            api::default_body("openai", "gpt", "off"),
            serde_json::json!({"model": {"provider": "openai", "modelId": "gpt"}, "thinkingLevel": "off"})
        );
        assert_eq!(
            api::scoped_body("openai", "gpt"),
            serde_json::json!({"provider": "openai", "modelId": "gpt"})
        );
    }
}
