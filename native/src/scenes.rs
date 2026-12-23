//! Scenes for `--scene`: states of the transcript a capture or a `--script` can reach without a server.

use rune::{Color, TextEdit};

use crate::State;
use crate::images::{Size, Source};
use crate::protocol::ClientAttachment;
use crate::state::Status;
use crate::theme::{Flavour, Theme};
use crate::ui::diff;

/// The unix milliseconds the scenes' clock starts at, so a capture is the same on every run.
const EPOCH: f64 = 1_750_000_800_000.0;

/// A picture of `width` x `height` blending two theme colours, for a sample that has no server to fetch from.
fn gradient(width: u32, height: u32, from: Color, to: Color) -> Vec<u8> {
    let channel = |a: f32, b: f32, at: f32| ((a + (b - a) * at).clamp(0.0, 1.0) * 255.0) as u8;
    (0..width * height)
        .flat_map(|at| {
            let (x, y) = (
                (at % width) as f32 / width as f32,
                (at / width) as f32 / height as f32,
            );
            let mix = (x + y) / 2.0;
            [
                channel(from.r, to.r, mix),
                channel(from.g, to.g, mix),
                channel(from.b, to.b, mix),
                255,
            ]
        })
        .collect()
}

/// The session list, with the first session open.
pub fn sample_list(s: &mut State) {
    let rows = r#"[
        {"id":1,"title":"Fix the composer on the phone","busy":true,"archived":false,"activeAt":3,"unseen":false,"cwd":"/home/me/pi","model":"anthropic/claude-sonnet-4-5","thinkingLevel":"high"},
        {"id":2,"title":"A session whose title is far too long to fit on one line of the session list, so it is cut","busy":false,"archived":false,"activeAt":2,"unseen":true},
        {"id":3,"title":null,"busy":false,"archived":false,"activeAt":null,"unseen":false}
    ]"#;
    *s.rows.edit() = serde_json::from_str(rows).unwrap_or_default();
    s.status = Status::Ready;
    s.connected = true;
    s.current = Some(1);
    // The address the sidebar's last line names, so a capture is the same on every run.
    s.servers.choose(s.servers.local());
}

pub fn sample(s: &mut State) {
    sample_list(s);
    // What a long session holds: groups with thinking, calls and a failed one, statistics, a
    // compaction, an answer that ended in an error, and one that is streaming now.
    // Fixed, so a capture is the same on every run (the clock stays at 0 headless): 2025-06-15 15:20:00 UTC.
    s.epoch = 1_750_000_800_000.0;
    let at = |ago: f64| s.epoch - ago * 1000.0;
    let hello = format!(
        r###"{{"type":"hello","session":1,"more":false,"model":"m","live":{{"busy":true,"startedAt":{live_start},
        "usage":{{"input":0,"output":0,"cost":0}},
        "tools":[{{"callId":"d","name":"bash","status":"running"}}],
        "blocks":[{{"type":"text","text":"The composer now keeps its height when the keyboard"}}]}},"entries":[
        {{"id":1,"kind":"compaction","summary":"## Goal\nThe composer jumps on the phone.\n\n- the shell is `web/src/app.tsx`"}},
        {{"id":2,"kind":"user","text":"The composer jumps when the keyboard opens on the phone. Fix it.","at":{t0}}},
        {{"id":3,"kind":"assistant","blocks":[{{"type":"thinking","text":"The visual viewport shrinks when the keyboard opens, so anything sized from the window jumps."}},{{"type":"toolCall","id":"a","name":"read","args":{{"path":"web/src/composer/composer.tsx"}}}},{{"type":"toolCall","id":"b","name":"grep","args":{{"pattern":"visualViewport"}}}}],
          "stats":{{"model":"claude-sonnet-4-5","thinkingLevel":"high","stopReason":"toolUse","input":18400,"cached":12000,"output":640,"cost":0.043,"startedAt":{t1},"durationMs":4200}}}},
        {{"id":4,"kind":"toolResult","callId":"a","name":"read","text":"one\ntwo\nthree","isError":false,"at":{t2},"durationMs":12}},
        {{"id":5,"kind":"toolResult","callId":"b","name":"grep","text":"No matches found","isError":false,"at":{t2}}},
        {{"id":6,"kind":"assistant","blocks":[{{"type":"text","text":"Looking at **the composer** first:\n\n```ts\nconst height = visualViewport.height;\n```"}},{{"type":"toolCall","id":"c","name":"edit","args":{{"path":"web/src/composer/composer.tsx","edits":[{{"oldText":"a\nb","newText":"a\nc\nd"}}]}}}},{{"type":"toolCall","id":"e","name":"read","args":{{"path":"/home/me/.pi/agent/skills/tdd/SKILL.md"}}}},{{"type":"toolCall","id":"f","name":"bash","args":{{"command":"pnpm test"}}}}],
          "stats":{{"model":"claude-sonnet-4-5","thinkingLevel":"high","stopReason":"toolUse","input":21000,"cached":0,"output":900,"cost":0.061,"startedAt":{t3},"durationMs":6100}}}},
        {{"id":7,"kind":"toolResult","callId":"c","name":"edit","text":"ok","isError":false,"at":{t3},"durationMs":30}},
        {{"id":8,"kind":"toolResult","callId":"e","name":"read","text":"skill","isError":false,"at":{t3}}},
        {{"id":9,"kind":"toolResult","callId":"f","name":"bash","text":"ℹ pass 46\nℹ fail 2\nℹ duration_ms 3112.5","isError":true,"at":{t3},"durationMs":3200}},
        {{"id":10,"kind":"user","text":"Now the sidebar does the same.","at":{t4}}},
        {{"id":11,"kind":"assistant","blocks":[{{"type":"thinking","text":"..."}}],"error":"529 {{\"type\":\"error\",\"error\":{{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}},\"request_id\":\"req_011\"}}",
          "stats":{{"model":"claude-sonnet-4-5","stopReason":"error","input":22000,"cached":0,"output":0,"cost":0,"startedAt":{t4},"durationMs":900}}}},
        {{"id":12,"kind":"user","text":"Try again.","at":{t5}}},
        {{"id":13,"kind":"assistant","blocks":[{{"type":"thinking","text":"Run the checks before answering."}},{{"type":"toolCall","id":"d","name":"bash","args":{{"command":"pnpm check"}}}}],
          "stats":{{"model":"claude-sonnet-4-5","thinkingLevel":"high","stopReason":"toolUse","input":22400,"cached":19000,"output":120,"cost":0.012,"startedAt":{t6},"durationMs":2000}}}}
    ]}}"###,
        t0 = at(600.0),
        t1 = at(595.0),
        t2 = at(590.0),
        t3 = at(560.0),
        t4 = at(300.0),
        t5 = at(20.0),
        t6 = at(14.0),
        live_start = at(8.0),
    );
    if let Ok(event) = serde_json::from_str(&hello) {
        s.conversation.apply(event);
    }
    s.now = s.epoch;
}

/// A session with older entries still to ask for: the room above its first turn.
pub fn sample_older(s: &mut State) {
    sample_list(s);
    let hello = r#"{"type":"hello","session":1,"more":true,"model":"m","live":{"busy":false},"entries":[
        {"id":8,"kind":"user","text":"What did we decide about the composer?"},
        {"id":9,"kind":"assistant","blocks":[{"type":"text","text":"To keep its height when the keyboard opens."}]}]}"#;
    if let Ok(event) = serde_json::from_str(hello) {
        s.conversation.apply(event);
    }
}

/// A session whose stream has not answered yet.
pub fn sample_loading(s: &mut State) {
    sample_list(s);
}

pub fn sample_drawer(s: &mut State) {
    sample(s);
    s.shell.drawer.open();
}

/// The home page: sessions at work, one that finished unseen, and the recent ones, each in its folder.
pub fn home(s: &mut State) {
    sample_list(s);
    s.epoch = EPOCH;
    s.now = EPOCH;
    let at = |ago: f64| EPOCH - ago * 1000.0;
    let rows = format!(
        r#"[
        {{"id":1,"title":"Fix the composer on the phone","busy":true,"archived":false,"activeAt":{a1},"unseen":false,"cwd":"/home/me/pi"}},
        {{"id":4,"title":"Port the shell frame to Rune","busy":true,"archived":false,"activeAt":{a4},"unseen":true,"cwd":"/home/me/pi-durable-agent"}},
        {{"id":2,"title":"A session whose title is far too long to fit on one line of the home page, so it is cut","busy":false,"archived":false,"activeAt":{a2},"unseen":true,"cwd":"/home/me/pi"}},
        {{"id":5,"title":"Why does the stream reconnect twice?","busy":false,"archived":false,"activeAt":{a5},"unseen":false,"cwd":"/home/me/pi-durable-agent"}},
        {{"id":6,"title":"Rename the folder tones","busy":false,"archived":false,"activeAt":{a6},"unseen":false,"cwd":"/home/me/notes"}},
        {{"id":7,"title":"Draft the release notes","busy":false,"archived":false,"activeAt":{a7},"unseen":false,"cwd":"/home/me/notes"}},
        {{"id":3,"title":null,"busy":false,"archived":false,"activeAt":null,"unseen":false}}
    ]"#,
        a1 = at(30.0),
        a4 = at(240.0),
        a2 = at(3.0 * 3600.0),
        a5 = at(26.0 * 3600.0),
        a6 = at(4.0 * 86_400.0),
        a7 = at(12.0 * 86_400.0),
    );
    *s.rows.edit() = crate::protocol::shown(serde_json::from_str(&rows).unwrap_or_default());
    s.current = None;
}

/// A session with the fields extensions send to the status bar's three places and under the title.
pub fn status(s: &mut State) {
    busy_session(s);
    let fields = r#"[
        {"source":"context","slot":"start","text":"61%","label":"ctx","meter":{"fill":0.61},"title":"Context used"},
        {"source":"git","slot":"center","text":"feat/shell-frame","label":"branch"},
        {"source":"budget","slot":"end","text":"$4.10","meter":{"fill":0.92,"tone":"danger"}},
        {"source":"clock","slot":"end","text":"15:20","label":"time"},
        {"source":"worktree","slot":"title","text":"worktree: native-prototype"},
        {"source":"elsewhere","slot":"composer","text":"in the composer's line"}
    ]"#;
    let live = format!(r#"{{"type":"live","session":1,"live":{{"busy":true,"status":{fields}}}}}"#);
    if let Ok(event) = serde_json::from_str(&live) {
        s.conversation.apply(event);
    }
}

/// The menu under the state of the app, open over sessions at work and one finished unseen, while this one works.
pub fn working(s: &mut State) {
    let rows = {
        home(s);
        std::mem::take(s.rows.edit())
    };
    sample(s);
    *s.rows.edit() = rows;
    s.shell.working.open();
}

/// The sidebar folded to its rail.
pub fn collapsed(s: &mut State) {
    sample(s);
    s.shell.collapsed = true;
}

/// The sidebar dragged wider than its default.
pub fn resized(s: &mut State) {
    sample(s);
    s.shell.sidebar.set_width(360.0);
}

/// Another session's notice, at the top right: pressing it opens that session.
pub fn alert(s: &mut State) {
    use crate::composer::notice::{Tone, say_session};
    sample(s);
    say_session(
        s,
        &mut rune::Tx::default(),
        Tone::Success,
        2,
        "Port the shell frame to Rune".to_owned(),
        Some("Finished: 14 files changed, checks pass".to_owned()),
    );
}

/// Folders and sections as the sidebar groups them: a folder with a name, a hue and more sessions than a page, a worktree
/// under its repository, one folded folder showing what waits in it, an extension's mark, a session that works through
/// the ones it started, and the sessions that have no folder.
pub fn folders(s: &mut State) {
    use crate::folders::{FolderColor, FolderLayout, FolderLook, FolderSection};
    use crate::shell::sessions::Layout;
    sample_list(s);
    s.epoch = EPOCH;
    s.now = EPOCH;
    let at = |ago: f64| EPOCH - ago * 1000.0;
    let pi = "/home/me/pi-durable-agent";
    let tree = "/home/me/worktrees/pi-durable-agent/native";
    let titles = [
        "Port the shell frame to Rune",
        "Fix the composer on the phone",
        "Why does the stream reconnect twice?",
        "Rename the folder tones",
        "Draft the release notes",
        "Tidy the extension loader",
        "Explain the status bar",
    ];
    let mut rows: Vec<serde_json::Value> = titles
        .iter()
        .enumerate()
        .map(|(n, title)| {
            serde_json::json!({
                "id": 10 + n, "title": title, "cwd": pi, "busy": n == 0, "archived": false,
                "activeAt": at(60.0 * (n as f64 + 1.0) * 7.0), "unseen": n == 2,
            })
        })
        .collect();
    let mut more = |id: u64, title: &str, cwd: Option<&str>, ago: f64, extra: serde_json::Value| {
        let mut row = serde_json::json!({
            "id": id, "title": title, "cwd": cwd, "busy": false, "archived": false,
            "activeAt": at(ago), "unseen": false,
        });
        row.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        rows.push(row);
    };
    more(
        20,
        "Native client, milestone two",
        Some(tree),
        90.0,
        serde_json::json!({"under": pi}),
    );
    more(
        21,
        "Spike the swipe back",
        Some(tree),
        3.0 * 3600.0,
        serde_json::json!({"under": pi}),
    );
    more(
        30,
        "Sort the reading list",
        Some("/home/me/notes"),
        26.0 * 3600.0,
        serde_json::json!({}),
    );
    more(
        31,
        "Meeting notes",
        Some("/home/me/notes"),
        5.0 * 86_400.0,
        serde_json::json!({"unseen": true}),
    );
    more(
        40,
        "Deploy the status page",
        Some("/home/me/ops"),
        2.0 * 86_400.0,
        serde_json::json!({"mark": "Waiting for a review"}),
    );
    more(
        50,
        "A question with no folder",
        None,
        10.0 * 86_400.0,
        serde_json::json!({}),
    );
    more(
        11_000,
        "Subagent: read the rune docs",
        Some(pi),
        20.0,
        serde_json::json!({"parent": 11, "busy": true}),
    );
    *s.rows.edit() = crate::protocol::shown(
        serde_json::from_value(serde_json::Value::Array(rows)).unwrap_or_default(),
    );
    s.current = Some(11);
    // On a phone the list is the sheet; a wide window ignores this.
    s.shell.drawer.open();
    let mut layout = FolderLayout {
        order: [
            "section:work",
            pi,
            "/home/me/ops",
            "section:later",
            "/home/me/notes",
        ]
        .map(str::to_owned)
        .to_vec(),
        collapsed: vec!["/home/me/ops".to_owned()],
        ..FolderLayout::default()
    };
    layout.folders.insert(
        pi.to_owned(),
        FolderLook {
            name: Some("Pi agent".to_owned()),
            color: Some(FolderColor::Teal),
        },
    );
    layout.folders.insert(
        "/home/me/notes".to_owned(),
        FolderLook {
            name: None,
            color: Some(FolderColor::Yellow),
        },
    );
    layout.sections.insert(
        "section:work".into(),
        FolderSection {
            name: "Work".into(),
        },
    );
    layout.sections.insert(
        "section:later".into(),
        FolderSection {
            name: "Later".into(),
        },
    );
    s.sessions.layout = Layout::Held(layout);
}

/// A session's menu open.
pub fn row_menu(s: &mut State) {
    use crate::shell::sessions::Target;
    folders(s);
    s.sessions.menu_for = Some(Target::Session(11));
    s.sessions.menu.open();
}

/// A folder's menu open, its colours submenu not.
pub fn folder_menu(s: &mut State) {
    use crate::shell::sessions::Target;
    folders(s);
    s.sessions.menu_for = Some(Target::Folder("/home/me/pi-durable-agent".into()));
    s.sessions.menu.open();
}

/// The rename form of a session.
pub fn rename(s: &mut State) {
    folders(s);
    crate::shell::sessions::start_rename(s, 11);
}

/// The question before a delete.
pub fn delete(s: &mut State) {
    folders(s);
    crate::shell::sessions::ask_delete(s, 11);
}

/// The search for "sid": the sessions and folders it found, with what matched picked out.
pub fn search(s: &mut State) {
    folders(s);
    s.sessions.search.open = true;
    s.sessions.search.query = TextEdit::new("pi fix");
}

/// The archive's toast, with its Undo.
pub fn undo(s: &mut State) {
    use crate::composer::notice::{Tone, say_with_action};
    folders(s);
    say_with_action(
        s,
        &mut rune::Tx::default(),
        Tone::Success,
        "Session archived",
        4.0,
        "Undo",
        |_, _| {},
    );
}

/// New session: the picker over the server's folders, a favourite and the recent ones on the left.
pub fn folder_picker(s: &mut State) {
    use crate::api::{Dir, FolderPage};
    use crate::shell::folder_picker::{Browse, FolderPicker};
    folders(s);
    let dirs = [
        "Documents",
        "notes",
        "ops",
        "pi-durable-agent",
        "projects",
        "worktrees",
    ]
    .map(|name| Dir {
        name: name.to_owned(),
        path: format!("/home/me/{name}"),
    })
    .to_vec();
    let mut browse = Browse::new(
        "/home/me/pi-durable-agent",
        vec![
            "/home/me/pi-durable-agent".to_owned(),
            "/home/me/notes".to_owned(),
            "/home/me/ops".to_owned(),
        ],
    );
    browse.favourites = vec!["/home/me/projects".to_owned()];
    browse.favourites_loaded = true;
    browse.page = Some(FolderPage {
        path: "/home/me".to_owned(),
        parent: Some("/home".to_owned()),
        home: "/home/me".to_owned(),
        dirs,
    });
    browse.listed = Some("/home/me".to_owned());
    browse.selected = Some("/home/me/pi-durable-agent".to_owned());
    browse.refocus = false;
    s.folder_picker = FolderPicker::Open(Box::new(browse));
}

/// The settings sheet over the sample: the session's model and folder, the switches of the extensions that ask for
/// one, and the server's addresses, the remote one in use because the local one does not answer.
pub fn settings(s: &mut State) {
    sample(s);
    s.servers = crate::api::Servers::new(
        "http://127.0.0.1:8788",
        Some("https://studio.tail1a2b3.ts.net:8443"),
    );
    s.servers.choose("https://studio.tail1a2b3.ts.net:8443");
    s.shell.settings = true;
    s.settings.extensions.rows = serde_json::from_str(
        r#"[
        {"name":"auto-title","title":"Auto titles","description":"Name a session from its first question.","toggle":true,"enabled":true,"installed":true},
        {"name":"cost-meter","title":"Cost meter","description":"Show what a session has spent under the composer.","toggle":true,"enabled":false,"installed":false},
        {"name":"git-status","title":"Git status","description":"The branch and its changes in the status bar.","enabled":true,"installed":false,"error":"Cannot find module './server/git.ts'"},
        {"name":"worktrees","title":"Worktrees","description":"Start a session in a new git worktree.","enabled":true,"installed":true}
    ]"#,
    )
    .ok();
    crate::shell::settings::server_shown(s, false, true);
}

/// The Extensions dialog over the sheet: each folder with its switch, its state, and why one did not load.
pub fn extensions(s: &mut State) {
    settings(s);
    s.settings.finder = Some(TextEdit::default());
}

/// The same, narrowed by a search.
pub fn extensions_found(s: &mut State) {
    settings(s);
    s.settings.finder = Some(TextEdit::new("git"));
}

/// The Appearance dialog over the sheet.
pub fn appearance(s: &mut State) {
    settings(s);
    s.settings.appearance = true;
}

pub fn appearance_latte(s: &mut State) {
    appearance(s);
    s.theme = Theme::new(Flavour::Latte);
}

/// An address that cannot be saved: what is wrong, over Save.
pub fn server(s: &mut State) {
    settings(s);
    crate::shell::settings::server_typed(s, "http://127.0.0.1:8788", "studio.local:8443");
}

pub fn sample_latte(s: &mut State) {
    sample(s);
    s.theme = Theme::new(Flavour::Latte);
}

/// A session of tool calls with their bodies, an edit's diff, pictures a call returned and a message
/// sent with a file, a quote, a skill and a mention. Every step is open, so a capture shows what
/// each body looks like.
pub fn tools(s: &mut State) {
    sample_list(s);
    s.epoch = EPOCH;
    s.now = EPOCH;
    let at = |ago: f64| EPOCH - ago * 1000.0;
    let hello = format!(
        r###"{{"type":"hello","session":1,"more":false,"model":"m","live":{{"busy":false}},"entries":[
        {{"id":1,"kind":"user","at":{t0},"text":"> the composer jumps when the keyboard opens\n\n/skill:tdd please fix it, see @web/src/composer/composer.tsx.",
          "files":[{{"name":"shot.png","path":"/uploads/shot.png","size":48213,"image":true}},{{"name":"notes.pdf","path":"/uploads/notes.pdf","size":120400,"image":false}}]}},
        {{"id":2,"kind":"assistant","blocks":[
          {{"type":"toolCall","id":"a","name":"bash","args":{{"command":"pnpm test"}}}},
          {{"type":"toolCall","id":"b","name":"read","args":{{"path":"web/src/composer/composer.tsx"}}}},
          {{"type":"toolCall","id":"c","name":"write","args":{{"path":"notes/plan.md","content":"# Plan\n\n- keep the height\n- add a test\n"}}}},
          {{"type":"toolCall","id":"d","name":"edit","args":{{"path":"web/src/composer/composer.tsx","edits":[{{"oldText":"a","newText":"b"}}]}}}},
          {{"type":"toolCall","id":"e","name":"fetch","args":{{"url":"https://example.com/status","timeout":5}}}},
          {{"type":"toolCall","id":"f","name":"bash","args":{{"command":"pnpm build"}}}},
          {{"type":"toolCall","id":"g","name":"read","args":{{"path":"/tmp/shots/after.png"}}}}],
          "stats":{{"model":"claude-sonnet-4-5","stopReason":"toolUse","input":21000,"cached":0,"output":900,"cost":0.061,"startedAt":{t1},"durationMs":6100}}}},
        {{"id":3,"kind":"toolResult","callId":"a","name":"bash","text":"ℹ tests 49\nℹ pass 47\nℹ fail 2\nℹ duration_ms 3112.5\n\nnot ok 12 - the composer keeps its height\n  ---\n  error: expected 640, got 412","isError":false,"truncated":true,"at":{t1},"durationMs":3200}},
        {{"id":4,"kind":"toolResult","callId":"b","name":"read","text":"import {{ useState }} from \"react\";\n\nexport function Composer() {{\n    const height = visualViewport.height;\n    const [draft, setDraft] = useState(\"\");\n\n    return <textarea value={{draft}} onChange={{(event) => setDraft(event.target.value)}} />;\n}}","isError":false,"at":{t1}}},
        {{"id":5,"kind":"toolResult","callId":"c","name":"write","text":"Wrote 4 lines","isError":false,"at":{t1}}},
        {{"id":6,"kind":"toolResult","callId":"d","name":"edit","text":"Edited","isError":false,"at":{t1},
          "diff":"  3 export function Composer() {{\n-4     const height = visualViewport.height;\n+4     const height = window.innerHeight;\n+5     const room = height - 120;\n  5     const [draft, setDraft] = useState(\"\");\n    ...\n 20 }}\n-21 export default Composer;\n+22 export default Composer;"}},
        {{"id":7,"kind":"toolResult","callId":"e","name":"fetch","text":"200 OK\n{{\"ok\":true}}","isError":false,"at":{t1}}},
        {{"id":8,"kind":"toolResult","callId":"f","name":"bash","text":"[error] src/composer.tsx(4,13): error TS2304: Cannot find name 'height'.\nCommand exited with code 2","isError":true,"at":{t1}}},
        {{"id":9,"kind":"toolResult","callId":"g","name":"read","text":"[info] Read image file [image/png].","isError":false,"images":[{{"mimeType":"image/png"}},{{"mimeType":"image/png"}}],"at":{t1}}},
        {{"id":10,"kind":"assistant","blocks":[{{"type":"text","text":"The composer now reads **window.innerHeight**:\n\n```ts\nconst height = window.innerHeight;\n```\n\nWhich of these should I keep?"}}],
          "stats":{{"model":"claude-sonnet-4-5","stopReason":"stop","input":22000,"cached":19000,"output":120,"cost":0.012,"startedAt":{t2},"durationMs":2000}}}}
    ]}}"###,
        t0 = at(120.0),
        t1 = at(100.0),
        t2 = at(80.0),
    );
    if let Ok(event) = serde_json::from_str(&hello) {
        s.conversation.apply(event);
    }
    let t = s.theme;
    let seed = |source: Source, size: Size, (w, h): (u32, u32), from: Color, to: Color| {
        s.images.seed(source, size, w, h, gradient(w, h, from, to));
    };
    for (index, (from, to)) in [(t.accent, t.info), (t.ok, t.warn)].into_iter().enumerate() {
        let source = Source::Entry {
            session: 1,
            entry: 9,
            index,
        };
        seed(source.clone(), Size::Thumb, (84, 84), from, to);
        seed(source, Size::Full, (1200, 750), from, to);
    }
    let upload = Source::Upload {
        path: "/uploads/shot.png".into(),
    };
    seed(upload.clone(), Size::Thumb, (84, 84), t.danger, t.spark);
    seed(upload, Size::Full, (800, 500), t.danger, t.spark);
    // Every step open, and the edit's card made as it is when its step is opened.
    for step in 0..7 {
        s.opened.insert(format!("t1:a0:{step}"));
    }
    s.opened.insert("t1:a0".into());
    s.viewport = (736.0, 600.0);
    if let Some(result) = s.conversation.entries.iter().find_map(|entry| match entry {
        crate::protocol::ClientEntry::ToolResult {
            diff: Some(text), ..
        } => Some(text.clone()),
        _ => None,
    }) {
        diff::prepare(s, 6, &result, Some("web/src/composer/composer.tsx"));
    }
}

/// A code mode script that ended and one still running: their calls as steps, each script folded under them.
pub fn script(s: &mut State) {
    sample_list(s);
    s.epoch = EPOCH;
    s.now = EPOCH;
    let at = |ago: f64| EPOCH - ago * 1000.0;
    let hello = format!(
        r###"{{"type":"hello","session":1,"more":false,"model":"m","live":{{"busy":true,"tools":[{{"callId":"b","name":"codemode","status":"running","calls":[
            {{"name":"edit","args":{{"path":"README.md"}},"status":"ok","durationMs":2}},
            {{"name":"bash","args":{{"command":"pnpm check && pnpm test"}},"status":"running"}}]}}]}},"entries":[
        {{"id":1,"kind":"user","at":{t0},"text":"Bump the packages and check them."}},
        {{"id":2,"kind":"assistant","blocks":[
          {{"type":"toolCall","id":"a","name":"codemode","args":{{"code":"const pkg = await tools.read({{ path: 'package.json' }});\nawait tools.edit({{ path: 'package.json', edits: [] }});\nreturn await tools.bash({{ command: 'pnpm install' }});"}}}}],
          "stats":{{"model":"claude-sonnet-4-5","stopReason":"toolUse","input":21000,"cached":0,"output":900,"cost":0.061,"startedAt":{t1},"durationMs":6100}}}},
        {{"id":3,"kind":"toolResult","callId":"a","name":"codemode","text":"Done in 2.5s","isError":false,"at":{t1},"durationMs":4100,"calls":[
            {{"name":"read","args":{{"path":"package.json"}},"status":"ok","durationMs":3}},
            {{"name":"edit","args":{{"path":"package.json"}},"status":"ok","durationMs":2}},
            {{"name":"bash","args":{{"command":"pnpm install --frozen-lockfile"}},"status":"error","durationMs":4000,"error":"Command exited with code 1"}}]}},
        {{"id":4,"kind":"assistant","blocks":[
          {{"type":"toolCall","id":"b","name":"codemode","args":{{"code":"await tools.edit({{ path: 'README.md', edits: [] }});\nreturn await tools.bash({{ command: 'pnpm check && pnpm test' }});"}}}}]}}
    ]}}"###,
        t0 = at(120.0),
        t1 = at(100.0),
    );
    if let Ok(event) = serde_json::from_str(&hello) {
        s.conversation.apply(event);
    }
    for key in [
        "t1:a0",
        "t1:a0:0",
        "t1:a0:0/c2",
        "t1:a0:0/script",
        "t1:a0:1",
    ] {
        s.opened.insert(key.into());
    }
}

/// `tools`, with edits laid out side by side where the column has room for it.
pub fn split(s: &mut State) {
    s.diff_layout = crate::diff::DiffLayout::Split;
    tools(s);
}

/// An answer to select from, and a quote already waiting above the composer.
pub fn quote(s: &mut State) {
    sample_list(s);
    s.epoch = EPOCH;
    s.now = EPOCH;
    let hello = r#"{"type":"hello","session":1,"more":false,"model":"m","live":{"busy":false},"entries":[
        {"id":1,"kind":"user","text":"What should the composer do when the keyboard opens?"},
        {"id":2,"kind":"assistant","blocks":[{"type":"text","text":"It should keep its height: read the visual viewport once, and do not size it from the window."}]}]}"#;
    if let Ok(event) = serde_json::from_str(hello) {
        s.conversation.apply(event);
    }
    s.quotes.add(1, "read the visual viewport once");
    s.quotes
        .add(1, "do not size it from the window,\nthat is what jumps");
}

/// A run going, which a message can steer, queue behind or interrupt: the modes menu open on Queue.
pub fn modes(s: &mut State) {
    busy_session(s);
    s.mode = crate::composer::send_modes::SendMode::FollowUp;
    s.modes_menu.open();
    s.draft = TextEdit::new("Also rename the field's key");
}

/// A busy session with two messages waiting, one of them an agent's, one with a quote and a file; and a
/// field the status line carries.
pub fn queue(s: &mut State) {
    busy_session(s);
    let queued = r###"[
        {"id":41,"mode":"steer","text":"> read the visual viewport once\n\nAnd keep the **safe area** in mind, whatever the window says about how tall it is: the answer should hold on a phone as well.","files":[{"name":"shot.png","path":"/uploads/shot.png","size":48213,"image":true},{"name":"notes.pdf","path":"/uploads/notes.pdf","size":120400,"image":false}]},
        {"id":42,"mode":"followUp","text":"Then run the whole suite."},
        {"id":43,"mode":"followUp","text":"The reviewer found two more places that do the same.","author":{"name":"Reviewer"}}
    ]"###;
    let status = r#"[
        {"source":"context","slot":"composer","text":"61%","label":"ctx","meter":{"fill":0.61},"title":"Context used"},
        {"source":"budget","slot":"composer","text":"$4.10","meter":{"fill":0.92,"tone":"danger"}},
        {"source":"model","slot":"composer","text":"claude-sonnet-4-5 · thinking high","label":"model"},
        {"source":"elsewhere","slot":"start","text":"not here"}
    ]"#;
    let live = format!(
        r#"{{"type":"live","session":1,"live":{{"busy":true,"queued":{queued},"status":{status}}}}}"#
    );
    if let Ok(event) = serde_json::from_str(&live) {
        s.conversation.apply(event);
    }
    s.queue_open = Some(42);
}

/// A busy session whose model failed, waiting 12 s to try again.
pub fn retry(s: &mut State) {
    busy_session(s);
    let live = format!(
        r#"{{"type":"live","session":1,"live":{{"busy":true,"retry":{{"at":{at},"error":"429 overloaded_error: Overloaded"}}}}}}"#,
        at = EPOCH + 12_000.0,
    );
    if let Ok(event) = serde_json::from_str(&live) {
        s.conversation.apply(event);
    }
}

/// The attach button's menu as iOS has it: the photo library or the files.
pub fn attach_menu(s: &mut State) {
    sample(s);
    s.attach_menu = Some(rune_kit::MenuState::with_open(true));
}

/// Files waiting to go: one uploading, a picture and a file that are up, and one that failed.
pub fn attach(s: &mut State) {
    use crate::composer::attachments::{Failure, Files, Upload};
    quote(s);
    s.quotes = crate::quote::Quotes::default();
    let t = s.theme;
    s.images.seed(
        Source::Upload {
            path: "/uploads/shot.png".into(),
        },
        Size::Thumb,
        84,
        84,
        gradient(84, 84, t.danger, t.spark),
    );
    let sent = |name: &str, path: &str, size: f64, image: bool| ClientAttachment {
        name: name.into(),
        path: path.into(),
        size,
        image,
    };
    s.files = Files::default();
    s.files.add_sent(
        1,
        &[
            sent("shot.png", "/uploads/shot.png", 48213.0, true),
            sent("notes.pdf", "/uploads/notes.pdf", 120_400.0, false),
        ],
    );
    s.files.add(
        1,
        "building-with-a-long-name.log",
        0,
        false,
        Upload::Uploading,
    );
    s.files
        .add(1, "screen.png", 0, true, Upload::Failed(Failure::Failed));
    s.files.add(
        1,
        "recording.mov",
        0,
        false,
        Upload::Failed(Failure::TooLarge),
    );
    s.draft = TextEdit::new("Here is what I saw");
}

/// Files dragged over the window.
pub fn drop(s: &mut State) {
    quote(s);
    s.dropping = true;
}

/// The conversation of a run going on, with nothing waiting: what the send modes are for.
fn busy_session(s: &mut State) {
    sample_list(s);
    s.epoch = EPOCH;
    s.now = EPOCH;
    let hello = format!(
        r#"{{"type":"hello","session":1,"more":false,"model":"m","live":{{"busy":true,"startedAt":{start},"tools":[{{"callId":"a","name":"bash","status":"running"}}],
        "blocks":[{{"type":"text","text":"Running the checks now."}}]}},"entries":[
        {{"id":1,"kind":"user","text":"The composer jumps when the keyboard opens on the phone. Fix it.","at":{start}}},
        {{"id":2,"kind":"assistant","blocks":[{{"type":"toolCall","id":"a","name":"bash","args":{{"command":"pnpm check"}}}}]}}]}}"#,
        start = EPOCH - 12_000.0,
    );
    if let Ok(event) = serde_json::from_str(&hello) {
        s.conversation.apply(event);
    }
}

/// A queued message the agent had already taken, and the notice that says so.
pub fn notice(s: &mut State) {
    use crate::composer::notice::{Tone, say};
    queue(s);
    say(
        s,
        &mut rune::Tx::default(),
        Tone::Error,
        "The agent is already reading that message",
    );
}

/// The skills and files a session offers, as the server answers them.
fn offers(s: &mut State) {
    s.completion.set_skills(serde_json::from_str(
        r#"[{"name":"tdd","description":"Test-driven development: red, green, refactor"},
            {"name":"rune","description":"How to write the native client on Rune without fighting the framework"},
            {"name":"commit-message","description":"Write a conventional commit message"}]"#,
    )
    .unwrap_or_default());
    s.completion.set_files(
        [
            "web/src/composer/composer.tsx",
            "web/src/composer/completion/use-completion.ts",
            "web/src/composer/completion/candidate.ts",
            "native/src/composer/mod.rs",
            "native/src/composer/completion.rs",
            "README.md",
            "docs/conventions.md",
        ]
        .map(str::to_owned)
        .to_vec(),
    );
}

/// A `/` typed at the start: the commands and the skills, the mark on the second.
pub fn slash(s: &mut State) {
    quote(s);
    s.quotes = crate::quote::Quotes::default();
    offers(s);
    s.draft = TextEdit::new("/");
    s.completion.marked = 1;
}

/// An `@` mention in the middle of a message: the files that fit it.
pub fn mention(s: &mut State) {
    quote(s);
    s.quotes = crate::quote::Quotes::default();
    offers(s);
    s.draft = TextEdit::new("Look at @comp");
}

fn catalogue() -> crate::protocol::Models {
    let model = |provider: &str, id: &str, name: &str, window: u32, levels: &[&str]| {
        serde_json::json!({"provider": provider, "id": id, "name": name, "contextWindow": window,
            "reasoning": !levels.is_empty(), "levels": levels})
    };
    let sonnet = model(
        "anthropic",
        "claude-sonnet-4-5",
        "Claude Sonnet 4.5",
        200_000,
        &["off", "minimal", "low", "medium", "high"],
    );
    let opus = model(
        "anthropic",
        "claude-opus-4-1",
        "Claude Opus 4.1",
        200_000,
        &["off", "low", "medium", "high", "xhigh"],
    );
    let gpt = model(
        "openai",
        "gpt-5",
        "GPT-5",
        400_000,
        &["minimal", "low", "medium", "high"],
    );
    let flash = model(
        "google",
        "gemini-2.5-flash",
        "Gemini 2.5 Flash",
        1_048_576,
        &["off"],
    );
    let models = serde_json::json!({
        "scoped": [sonnet, opus],
        "all": [sonnet, opus, gpt, flash],
        "default": {"provider": "anthropic", "modelId": "claude-opus-4-1", "thinkingLevel": "high"},
    });
    serde_json::from_value(models).unwrap_or_default()
}

/// The model picker over a session that answers with Sonnet at `high`, on its scoped tab.
pub fn picker(s: &mut State) {
    quote(s);
    s.quotes = crate::quote::Quotes::default();
    s.picker = crate::composer::model_menu::Picker::opened(
        catalogue(),
        Some("anthropic/claude-sonnet-4-5".into()),
    );
}

/// The same on its `all` tab, with another model marked at a level it has.
pub fn picker_all(s: &mut State) {
    picker(s);
    if let Some(menu) = s.picker.menu_mut() {
        menu.tab = crate::composer::model_menu::Tab::All;
        menu.chosen = Some("openai/gpt-5".into());
        menu.thinking = Some("medium".into());
    }
}
