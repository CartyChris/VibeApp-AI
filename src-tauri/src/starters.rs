//! Starting points better than a blank page.
//!
//! A model that has to invent buttons, sheets, a game loop and sound every time
//! spends most of its reply on them, and a small model gets them wrong. These
//! two libraries are plain scripts with nothing to download: the project starts
//! as something that already works, and the model is told what it can call.
//!
//! The library lives in `vibe-kit/`, which `project::is_generated` keeps out of
//! the context and the audits. What the model needs to know about it is the
//! short reference here instead of the source.

use crate::state::safe_join;
use anyhow::{anyhow, Result};
use serde::Serialize;
use std::fs;
use std::path::Path;

#[derive(Serialize, Clone)]
pub struct Starter {
    pub id: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    /// Project kinds it suits.
    pub kinds: &'static [&'static str],
}

pub fn all() -> Vec<Starter> {
    vec![
        Starter {
            id: "app",
            label: "App kit",
            hint: "Tabs, lists, sheets, charts, saving, light and dark. Starts as a working app the AI reshapes.",
            kinds: &["mobile", "web", "tool"],
        },
        Starter {
            id: "arcade",
            label: "Arcade kit",
            hint: "Title screen, controls, sound, particles, tile maps and best scores. Starts as a playable game.",
            kinds: &["game"],
        },
    ]
}

const KIT_CSS: &str = include_str!("../assets/kit-app/kit.css");
const KIT_JS: &str = include_str!("../assets/kit-app/kit.js");
const ARCADE_JS: &str = include_str!("../assets/kit-arcade/arcade.js");

/// The library: safe to add to any project.
fn library(id: &str) -> &'static [(&'static str, &'static str)] {
    match id {
        "app" => &[("vibe-kit/kit.css", KIT_CSS), ("vibe-kit/kit.js", KIT_JS)],
        "arcade" => &[("vibe-kit/arcade.js", ARCADE_JS)],
        _ => &[],
    }
}

/// The example built on it: only for a project that has nothing yet.
fn example(id: &str) -> &'static [(&'static str, &'static str)] {
    match id {
        "app" => &[
            ("index.html", include_str!("../assets/kit-app/index.html")),
            ("app.css", include_str!("../assets/kit-app/app.css")),
            ("app.js", include_str!("../assets/kit-app/app.js")),
        ],
        "arcade" => &[
            ("index.html", include_str!("../assets/kit-arcade/index.html")),
            ("game.js", include_str!("../assets/kit-arcade/game.js")),
        ],
        _ => &[],
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Write a starter. The example goes in only when `with_example`, and a file
/// that is already there is never touched. Returns what was written.
pub fn add(id: &str, name: &str, root: &Path, with_example: bool) -> Result<Vec<String>> {
    if library(id).is_empty() {
        return Err(anyhow!("There is no starter called \"{id}\"."));
    }
    let mut out = Vec::new();
    let extra = if with_example { example(id) } else { &[] };
    for (rel, body) in library(id).iter().chain(extra) {
        let p = safe_join(root, rel)?;
        if p.exists() {
            continue;
        }
        if let Some(d) = p.parent() {
            fs::create_dir_all(d)?;
        }
        fs::write(&p, body.replace("{{NAME}}", &esc(name)))?;
        out.push(rel.to_string());
    }
    Ok(out)
}

/// What the model is told when a kit is in the project. `has` says whether a
/// path exists, so a kit that was deleted is never described.
pub fn prompt_block(has: impl Fn(&str) -> bool) -> String {
    let mut s = String::new();
    if has("vibe-kit/kit.js") && has("vibe-kit/kit.css") {
        s.push_str(APP_REFERENCE);
    }
    if has("vibe-kit/arcade.js") {
        s.push_str(ARCADE_REFERENCE);
    }
    s
}

const APP_REFERENCE: &str = r#"
# The app kit in this project

`vibe-kit/kit.css` and `vibe-kit/kit.js` are already here and already look right on every phone, in light and dark. Build with them instead of writing your own buttons, sheets, storage or icons. Never edit, rewrite or re-emit anything in `vibe-kit/`; put this app's look in app.css by overriding tokens (`--accent`, `--on-accent`, `--bg`, `--surface`, `--radius`, `--font`; dark values go in `:root[data-theme="dark"]` and `@media (prefers-color-scheme: dark)`). If the page still holds the example list app, replace its content with what was asked for. Load order: kit.css, app.css, then kit.js, app.js as plain scripts at the end of body (not type="module").

Layout: `<body class="app">` holds `<section class="screen" id="x">` for each screen (the first is `screen on`) and `<nav class="tabs"><button data-to="x" data-icon="home">Home</button>…</nav>`. Switching, safe areas and the wide-screen side rail are automatic; `Kit.go('x')` switches from code, and `document` gets a `screen` event.
Classes: card, stack, row, grid (`--col: 200px`), head, list + item, stat, empty, btn (primary, danger, plain, wide, icon-only), fab, field + input, check, switch, seg (buttons with aria-pressed), chip, avatar, bar (`--at: 40%`), muted, small, num, grow, clip.
Script (all on `Kit`):
- `h('button', { class: 'btn', onclick: fn }, 'Save', icon('plus'))` makes elements; strings are always text. `icon(name)`: home search plus minus check x gear user heart star trash edit calendar clock chart list bell play pause back forward up down sun moon camera image map bag book filter share lock music bolt fire repeat info.
- `const db = Kit.store('name', { items: [] })` is saved on the device: `db.get()`, `db.set({…})`, `db.set(s => { s.items.push(x); })`.
- `Kit.view('#list', () => h(…), db)` draws into an element and redraws when the store changes. Use it for anything that shows data.
- `Kit.sheet({ title, body, actions: [{ label, kind: 'primary', run }] })`, `await Kit.confirm({ title, text, ok, danger: true })`, `await Kit.ask({ title, label, placeholder })` (text or null), `Kit.toast('Deleted', { action: 'Undo', run })`.
- `Kit.chart([3, 5], { labels, kind: 'bar' | 'line', now })`, `Kit.ring(0.7, { label })`, `Kit.fmt.num / money / date / time / day()`, `Kit.theme('auto' | 'light' | 'dark')`, `Kit.haptic('light' | 'success' | 'error')`, `Kit.id()`.
"#;

const ARCADE_REFERENCE: &str = r#"
# The arcade kit in this project

`vibe-kit/arcade.js` is already here: the title, pause and game-over screens, best score, sound button, loop, scaling, keyboard, touch and `window.gameState` are done. Build the game with it in game.js and do not write your own. Never edit, rewrite or re-emit anything in `vibe-kit/`. If game.js still holds the example boat game, replace it with what was asked for. Both are plain scripts (not type="module"), arcade.js first.

```
Arcade.start({
  title: 'Name', how: 'One line on how to play', width: 360, height: 640, lives: 3, background: '#123', accent: '#fd6',
  controls: 'stick' | 'tap' | 'swipe' | 'pads',   // pads = on-screen left, right, A, B for platformers (buttons: 1 drops B)
  setup(g) {},            // every new game starts here
  update(g, dt) {},       // 60 times a second while playing
  backdrop(g, c) {},      // behind the camera    draw(g, c) {} // in the world, under the things
});
```
- Size: `g.w`, `g.h` (at least width × height; long screens see more). Time `g.t`, `g.level`. `g.camera`, `g.follow(thing, map)`.
- Things: `g.add('enemy', { x, y, w, h or r, vx, vy, draw(c, me) {}, update(me, dt) {} })` (x, y is the middle; draw is already moved there), `g.all('enemy')`, `thing.dead = true`, `g.hit(a, b)`. Set `g.player`.
- Input: `g.stick.x / y` (-1 to 1, from keys, drag or pads), `g.held('left')`, `g.pressed('a')` (also space and a tap), `g.pointer { x, y, down, tapped }`, `g.swipe`.
- Platformers: `const m = g.map(['#..P.', '#####'], 32, '#')`, `m.each((ch, x, y) => …)`, `m.at / set`, then each step add gravity to `p.vy` and call `g.move(p, dt, m)`, which stops at solid tiles and sets `p.ground`, `p.wall`, `p.roof`.
- Score: `g.points(10, x, y)`, `g.lose()` takes a life, `g.over()`, `g.win()`, `g.info('text beside the score')`.
- Feel: `g.burst(x, y, { color, count, speed })`, `g.shake(8)`, `g.freeze(.06)`, `g.flash('#f55')`, `g.text('Nice', x, y)`, `g.haptic('light')`, `g.after(sec, fn)`, `g.every(sec, fn)`, `g.rand(a, b)`, `g.pick(list)`, `g.clamp`, `g.lerp`.
- Sound, made on the spot: `g.sfx.play('coin' | 'jump' | 'hit' | 'boom' | 'shoot' | 'power' | 'win' | 'lose' | 'click', pitch)`, `g.sfx.music([0, 3, 7, null], { bpm: 110, root: 110 })`.
- Art: `const hero = Arcade.sprite(['.11.', '1221'], { 1: '#fff', 2: '#f55' }, 4)`, `hero.draw(c, 0, 0, { flip, angle, size })`, or draw shapes.
Every hit, pickup and jump should have a sound and a burst. Make it harder over time.
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project;

    fn made(id: &str) -> (String, Vec<(String, String)>) {
        let pid = format!("test-{}", uuid::Uuid::new_v4());
        let root = project::files_dir(&pid);
        add(id, "Mum & <Me>", &root, true).unwrap();
        let own = project::list_files(&pid).into_iter().filter(|f| f.is_text && !project::is_generated(&f.path))
            .map(|f| { let b = project::read_file(&pid, &f.path).unwrap(); (f.path, b) }).collect();
        (pid, own)
    }

    #[test]
    fn every_starter_passes_the_checks_a_models_work_is_held_to() {
        for s in all() {
            let (pid, own) = made(s.id);
            assert!(own.iter().any(|(p, b)| p == "index.html" && b.contains("<title>Mum &amp; &lt;Me&gt;</title>")), "{}", s.id);
            let root = project::files_dir(&pid);
            let mut every = own.clone();
            every.extend(library(s.id).iter().map(|(p, b)| (p.to_string(), b.to_string())));
            for (p, b) in &every {
                assert_eq!(crate::verify::check_file(p, b), vec![], "{p}");
                assert!(crate::offline::audit(p, b).is_empty(), "{p}: {:?}", crate::offline::audit(p, b));
            }
            assert_eq!(crate::wiring::check(&own, |p| fs::read_to_string(root.join(p)).ok()), vec![], "{}", s.id);
            let phone = crate::adapt::audit_many(&own);
            assert!(phone.is_empty(), "{phone:#?}");
            for (p, b) in own.iter().filter(|(p, _)| p.ends_with(".html")) {
                let a = crate::a11y::audit(p, b);
                assert!(a.is_empty(), "{p}: {a:#?}");
            }
            let _ = fs::remove_dir_all(project::dir(&pid));
        }
    }

    #[test]
    fn adding_a_kit_to_an_existing_project_changes_none_of_its_files() {
        let pid = format!("test-{}", uuid::Uuid::new_v4());
        let root = project::files_dir(&pid);
        project::write_file(&pid, "index.html", "mine").unwrap();
        project::write_file(&pid, "vibe-kit/kit.css", "my edit").unwrap();
        assert_eq!(add("app", "x", &root, false).unwrap(), ["vibe-kit/kit.js"]);
        assert_eq!(project::read_file(&pid, "index.html").unwrap(), "mine");
        assert_eq!(project::read_file(&pid, "vibe-kit/kit.css").unwrap(), "my edit");
        assert!(add("nope", "x", &root, false).is_err());
        let _ = fs::remove_dir_all(project::dir(&pid));
    }

    #[test]
    fn the_reference_names_only_what_the_library_really_has() {
        let (app, arcade) = (prompt_block(|p| p.starts_with("vibe-kit/kit.")), prompt_block(|p| p.ends_with("arcade.js")));
        assert!(app.contains("app kit") && !app.contains("arcade"));
        assert!(arcade.contains("arcade kit") && !arcade.contains("app kit"));
        assert_eq!(prompt_block(|_| false), "");
        let called = |text: &str, re: &str| -> Vec<String> {
            regex::Regex::new(re).unwrap().captures_iter(text).map(|c| c[1].to_string()).collect()
        };
        for name in called(&app, r"\bKit\.([a-z]+)") {
            assert!(KIT_JS.contains(&format!(" {name}: ")), "Kit.{name} is described but does not exist");
        }
        let icons = app.split("`icon(name)`: ").nth(1).unwrap().split('.').next().unwrap();
        for name in icons.split_whitespace() {
            assert!(KIT_JS.contains(&format!("{name}: 'M")), "no icon called {name}");
        }
        for name in called(&arcade, r"\bg\.([a-z]+)") {
            assert!(ARCADE_JS.contains(&format!(" {name}: ")) || ARCADE_JS.contains(&format!("g.{name} = ")), "g.{name} is described but does not exist");
        }
        for name in called(app.split("Classes: ").nth(1).unwrap().split('\n').next().unwrap(), r"(?:^|[ ,(])([a-z]{3,}(?:-only)?)(?:[,) .]|$)") {
            if !["buttons", "with", "item", "input"].contains(&name.as_str()) {
                assert!(KIT_CSS.contains(&format!(".{name}")), "no class called {name}");
            }
        }
    }
}
