//! Every view drawn to a file, with made-up content: to look at the design without
//! waiting for a song, a notification or a charger.

use std::sync::Arc;
use std::time::Instant;

use crate::art::{self, Art, GLOW, SIZES};
use crate::audio::Audio;
use crate::draw::Painter;
use crate::island::*;
use crate::media::Track;
use crate::settings::{Edge, K, Settings};
use crate::toasts::Toast;

fn picture(side: u32, a: [f32; 3], b: [f32; 3]) -> Vec<u8> {
    let mix = |i: usize, t: f32| ((a[i] + (b[i] - a[i]) * t) * 255.0) as u8;
    (0..side * side)
        .flat_map(|i| {
            let t = ((i % side) as f32 * 0.4 + (i / side) as f32 * 0.6) / side as f32;
            [mix(2, t), mix(1, t), mix(0, t), 255]
        })
        .collect()
}

fn art(a: [f32; 3], b: [f32; 3], accent: [f32; 3]) -> Option<Arc<Art>> {
    let copies = SIZES.map(art::pixels).iter().map(|&n| (n, picture(n, a, b))).collect();
    Some(Arc::new(Art { copies, glow: picture(GLOW, a, b), accent }))
}

/// `only` is one of the styles, or nothing for all of them.
pub fn run(dir: &str, only: Option<&str>) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(dir).unwrap();
    let toast = |app: &str, title: &str, body: &str, icon| Toast {
        app: app.into(),
        app_id: String::new(),
        title: title.into(),
        body: body.into(),
        icon,
        at: Instant::now(),
        new: true,
    };
    let prefs = Painter::new(crate::prefs::CANVAS.0, crate::prefs::CANVAS.1, 1.0)?;
    save(&format!("{dir}/settings.bmp"), &crate::prefs::snapshot(prefs, &Settings::default()));
    let icons = Painter::new(crate::prefs::CANVAS.0, 60.0, 2.0)?;
    icons.begin(crate::sys::Rect { left: 0, top: 0, right: icons.size.0, bottom: icons.size.1 })?;
    for (n, kind) in crate::sound::KINDS.into_iter().enumerate() {
        icons.icon(kind, crate::draw::r(10.0 + 50.0 * n as f32, 10.0, 40.0, 40.0), 28.0, crate::draw::white(1.0));
    }
    icons.end()?;
    save(&format!("{dir}/kinds.bmp"), &icons);
    for (style, floating, edge, scale) in [
        ("pill", 1, Edge::Top, 2.0),
        ("notch", 0, Edge::Top, 2.0),
        ("real", 1, Edge::Top, 1.0),
        ("left", 1, Edge::Left, 1.0),
        ("right", 0, Edge::Right, 1.0),
        ("bottom", 0, Edge::Bottom, 1.0),
    ] {
        if only.is_some_and(|o| o != style) {
            continue;
        }
        art::SCALE.store((scale * 1000.0) as u32, std::sync::atomic::Ordering::Relaxed);
        let mut set = Settings::default();
        set.set(K::Floating, floating);
        set.set(K::Edge, edge as i32);
        // The time shows in one of the styles.
        set.set(K::Clock, (style == "pill") as i32);
        let mut i = Island::new(Painter::new(CANVAS.0, CANVAS.1, scale)?, set, Audio::silent());
        i.power = Power { battery: true, percent: 97, plugged: true, saver: false };
        let shot = |i: &mut Island, name: &str, view| {
            i.show(view);
            i.settle();
            i.frame();
            save(&format!("{dir}/{style}-{name}.bmp"), &i.p);
        };
        shot(&mut i, "0-idle", View::Pill);
        i.notice(Some(true));
        shot(&mut i, "0-awake", View::Pill);
        i.notice(None);
        for (n, secs) in [0.6, 1.0, 1.55, 2.4].into_iter().enumerate() {
            i.demo_hello(secs);
            shot(&mut i, &format!("0{n}-hello"), View::Peek(crate::island::Peek::Hello));
        }
        shot(&mut i, "1-no-music", View::Open(Page::Music));
        shot(&mut i, "2-no-toasts", View::Open(Page::Inbox));
        i.set_track(Some(Track {
            title: "Slow Tide Under Glass (Extended Night Version)".into(),
            artist: "Harbor Lights".into(),
            app: "Spotify".into(),
            playing: true,
            pos: 72.0,
            at: Instant::now(),
            rate: 1.0,
            dur: 201.0,
            can_seek: true,
            art: art([0.13, 0.45, 0.52], [0.86, 0.72, 0.55], [0.35, 0.92, 1.0]),
        }));
        i.set_bars([0.5, 0.95, 0.65, 0.3]);
        i.add_toasts(vec![
            toast("Mail", "Your order has shipped", "Arriving Monday, 28 December", None),
            toast("Discord", "Mina", "did you see the new build? 🎉 it's so much smoother now, honestly", None),
            toast("Snipping Tool", "Screenshot copied to clipboard", "", art([0.9, 0.3, 0.3], [0.2, 0.5, 1.0], [1.0; 3])),
        ]);
        shot(&mut i, "3-playing", View::Pill);
        i.watch(crate::watch::Use { mic: vec!["Discord".into()], cam: vec!["Discord".into()], muted: false });
        shot(&mut i, "3a-dots", View::Pill);
        i.watch(Default::default());
        shot(&mut i, "4-music", View::Open(Page::Music));
        shot(&mut i, "5-inbox", View::Open(Page::Inbox));
        shot(&mut i, "6-month", View::Open(Page::Month));
        i.demo_lyrics("[00:55.00]Paper boats on the river tonight\n[01:05.00]Carry the city's borrowed light\n[01:11.00]And I'm still here, counting waves\n[01:14.00]Until the morning finds its way\n[01:18.00]Hold on to the quiet");
        i.set.set(K::Lyrics, 1);
        shot(&mut i, "6b-lyrics", View::Open(Page::Music));
        if style == "bottom" {
            // As with animations turned off in Windows.
            i.animate = false;
            for (name, by) in [("6f-later", 1), ("6g-earlier", -1), ("6h-reset", 0)] {
                (0..if by == 0 { 1 } else { 12 }).for_each(|_| i.demo_press(Act::Later(by)));
                shot(&mut i, name, View::Open(Page::Music));
            }
            i.animate = true;
        }
        shot(&mut i, "3b-line", View::Pill);
        i.ring();
        std::thread::sleep(std::time::Duration::from_millis(330));
        shot(&mut i, "3c-bell", View::Pill);
        i.show(View::Open(Page::Music)); // The bell above was heard.
        i.show(View::Pill);
        if style == "real" || style == "right" {
            film(&mut i, &format!("{dir}/film-{style}"));
        }
        i.demo_lyrics("[01:00.00]one\n[01:20.00]two");
        shot(&mut i, "3d-dots", View::Pill);
        i.demo_day("Mom's birthday, call her before noon");
        shot(&mut i, "6c-marked", View::Open(Page::Music));
        shot(&mut i, "6d-day", View::Peek(Peek::Day));
        i.show(View::Open(Page::Month));
        i.demo_typing("Dentist at 3");
        shot(&mut i, "6e-typing", View::Open(Page::Month));
        let use_of = |mic: &[&str], cam: &[&str], muted| crate::watch::Use {
            mic: mic.iter().map(|s| s.to_string()).collect(),
            cam: cam.iter().map(|s| s.to_string()).collect(),
            muted,
        };
        i.watch(use_of(&["Discord"], &[], false));
        shot(&mut i, "11-mic", View::Peek(Peek::Eyes));
        i.watch(use_of(&["Discord"], &["Brave Browser"], true));
        shot(&mut i, "12-cam", View::Peek(Peek::Eyes));
        shot(&mut i, "13-used", View::Open(Page::Music));
        shot(&mut i, "14-used-month", View::Open(Page::Month));
        shot(&mut i, "15-dots-line", View::Pill);
        let track = i.track.clone();
        i.set.set(K::Lyrics, 0);
        shot(&mut i, "16-dots", View::Pill);
        i.set_track(None);
        shot(&mut i, "17-dots-idle", View::Pill);
        i.set_track(track);
        i.watch(use_of(&[], &[], false));
        let power = std::mem::take(&mut i.power);
        shot(&mut i, "18-no-battery", View::Open(Page::Month));
        i.power = power;
        let speaker = |id: &str, name: &str, kind, main| crate::sound::Output { id: id.into(), name: name.into(), main, kind };
        let app = |name: &str, at, quiet, art| crate::sound::App { key: name.into(), name: name.into(), art, at, level: 0.8, quiet };
        let mut sounds = crate::sound::Sounds {
            outputs: vec![speaker("s", "Speakers", 0, true), speaker("p", "EPSON Projector UD", 6, false)],
            apps: vec![
                app("Brave Browser", 0, false, art([0.9, 0.3, 0.1], [1.0, 0.5, 0.2], [1.0; 3])),
                app("Claude", 0, true, None),
                app("Discord", 0, false, art([0.3, 0.4, 0.9], [0.4, 0.5, 1.0], [1.0; 3])),
                app("Reiner's Music", 1, false, art([0.9, 0.2, 0.4], [0.5, 0.1, 0.5], [1.0; 3])),
            ],
            stuck: None,
        };
        i.power.plugged = false;
        i.set.set(K::Percent, 1);
        for (percent, pick) in [(100, 0), (57, 1), (14, 2), (83, 3)] {
            i.power.percent = percent;
            i.show(View::Open(Page::Sound));
            i.settle();
            i.demo_sounds(sounds.clone(), pick);
            shot(&mut i, &format!("19-sound-{percent}"), View::Open(Page::Sound));
            i.drag = None;
            i.show(View::Pill);
        }
        sounds.outputs.extend((0..6).map(|n| speaker(&format!("{n}"), "AirPods Pro", n + 1, false)));
        sounds.apps.extend((0..5).map(|n| app(&format!("App {n}"), 0, false, None)));
        i.demo_sounds(sounds, 0);
        i.watch(use_of(&["Discord"], &[], false));
        shot(&mut i, "20-sound-many", View::Open(Page::Sound));
        i.watch(use_of(&[], &[], false));
        i.set.set(K::Percent, 0);
        i.power = Power { battery: true, percent: 97, plugged: true, saver: false };
        let mut switches = crate::controls::Switches {
            wifi: Some(true),
            network: "Harbor".into(),
            bluetooth: Some(true),
            hotspot: Some(false),
            light: Some(0.7),
            ..Default::default()
        };
        i.set_controls(Some(switches.clone()));
        shot(&mut i, "21-wifi", View::Open(Page::Music));
        shot(&mut i, "22-other-page", View::Open(Page::Month));
        i.set.set(K::Lyrics, 1);
        i.demo_lyrics("[00:55.00]Paper boats on the river tonight\n[01:05.00]Carry the city's borrowed light\n[01:11.00]And I'm still here, counting waves\n[01:14.00]Until the morning finds its way");
        i.watch(use_of(&["Discord"], &[], false));
        shot(&mut i, "22-tallest", View::Open(Page::Music));
        i.watch(use_of(&[], &[], false));
        i.set.set(K::Lyrics, 0);
        (switches.wifi, switches.bluetooth, switches.flight) = (Some(false), Some(false), true);
        switches.trouble = Some((crate::controls::What::Hotspot, "No internet"));
        i.set_controls(Some(switches.clone()));
        shot(&mut i, "23-flight", View::Open(Page::Music));
        i.demo_press(Act::Switch(crate::controls::What::Hotspot));
        i.set_controls(Some(switches.clone()));
        shot(&mut i, "23b-told", View::Open(Page::Music));
        shot(&mut i, "24-wifi-off", View::Open(Page::Month));
        i.set_controls(Some(crate::controls::Switches { wifi: Some(true), ..Default::default() }));
        shot(&mut i, "25-only-wifi", View::Open(Page::Music));
        i.set_controls(None);
        i.deal_toast(1);
        i.show(View::Peek(Peek::Toast));
        for n in 0..5 {
            i.dirty = true;
            i.frame();
            save(&format!("{dir}/{style}-7-lands-{n}.bmp"), &i.p);
            std::thread::sleep(std::time::Duration::from_millis(90));
        }
        std::thread::sleep(std::time::Duration::from_millis(700));
        shot(&mut i, "7-toast", View::Peek(Peek::Toast));
        i.show(View::Pill);
        for text in ["ok", "Are we still on for tonight? I can bring the projector and the speakers, but someone has to pick up the snacks on the way 🍿 and maybe a blanket"] {
            i.add_toasts(vec![toast("Discord", "Mina", text, art([0.3, 0.4, 0.9], [0.4, 0.5, 1.0], [1.0; 3]))]);
            i.deal_toast(1);
            i.show(View::Peek(Peek::Toast));
        }
        shot(&mut i, "7a-stack", View::Peek(Peek::Toast));
        i.hover(Some(if matches!(edge, Edge::Left | Edge::Right) { (CANVAS.0 / 2.0, CANVAS.1 / 2.0) } else { (CANVAS.0 / 2.0, if edge == Edge::Bottom { CANVAS.1 - 100.0 } else { 100.0 }) }));
        std::thread::sleep(std::time::Duration::from_millis(900));
        shot(&mut i, "7b-toast-long", View::Peek(Peek::Toast));
        i.hover(None);
        shot(&mut i, "7c-grouped", View::Open(Page::Inbox));
        i.show(View::Pill);
        for text in ["hey", "are you home?", "I found the good popcorn 🍿", "the projector works!!", "we start at 8, don't be late", "ok I'm outside, open the door"] {
            i.add_toasts(vec![toast("Discord", "Mina", text, art([0.3, 0.4, 0.9], [0.4, 0.5, 1.0], [1.0; 3]))]);
        }
        i.show(View::Pill);
        i.deal_toast(1);
        i.show(View::Peek(Peek::Toast));
        std::thread::sleep(std::time::Duration::from_millis(1000));
        i.settle();
        i.hover(Some(if matches!(edge, Edge::Left | Edge::Right) { (CANVAS.0 / 2.0, CANVAS.1 / 2.0) } else { (CANVAS.0 / 2.0, if edge == Edge::Bottom { CANVAS.1 - 100.0 } else { 100.0 }) }));
        shot(&mut i, "7c2-spread", View::Peek(Peek::Toast));
        i.hover(None);
        shot(&mut i, "7d-many", View::Open(Page::Inbox));
        i.demo_press(Act::Pile(0));
        for n in 0..3 {
            i.dirty = true;
            i.frame();
            save(&format!("{dir}/{style}-7d-opens-{n}.bmp"), &i.p);
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        shot(&mut i, "7d2-open", View::Open(Page::Inbox));
        i.hover(Some((CANVAS.0 / 2.0, 120.0)));
        i.wheel(-2.0);
        shot(&mut i, "7e-scrolled", View::Open(Page::Inbox));
        i.hover(None);
        {
            i.show(View::Pill);
            shot(&mut i, "pill", View::Pill);
            use crate::island::tricks::{ALL, Trick};
            for (n, trick) in ALL.into_iter().enumerate() {
                let most = if trick == Trick::Word { 3 } else { 4 };
                for part in 0..most {
                    i.demo_trick(trick, [0.35, 0.75, 1.1, 1.6][part]);
                    i.frame();
                    std::thread::sleep(std::time::Duration::from_millis(1));
                    i.demo_trick(trick, [0.35, 0.75, 1.1, 1.6][part]);
                    i.settle();
                    i.dirty = true;
                    i.frame();
                    save(&format!("{dir}/{style}-trick-{n}-{part}.bmp"), &i.p);
                }
            }
            i.show(View::Pill);
        }
        if i.has_phone() {
            let mut now = crate::link::Now::default();
            i.set_link(now.clone());
            shot(&mut i, "26-connect", View::Open(Page::Phone));
            now.on = true;
            now.code = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567ABCDEFGHIJKLMNOPQRST/41837/192.168.1.20/DESKTOP-ABC1234.LOCAL".into();
            i.set_link(now.clone());
            shot(&mut i, "27-code", View::Open(Page::Phone));
            (now.phone, now.here) = (Some("iPhone".into()), true);
            i.set_link(now.clone());
            shot(&mut i, "28-linked", View::Open(Page::Phone));
            i.phone.over = true;
            i.retarget();
            shot(&mut i, "29-over", View::Open(Page::Phone));
            i.phone.over = false;
            let item = |name: &str, size, from_phone, there, art| crate::link::Item {
                id: name.into(),
                kind: crate::link::Kind::File,
                name: name.into(),
                size,
                path: name.into(),
                from_phone,
                there,
                art,
            };
            now.items = vec![
                item("IMG_4821.HEIC", 2_310_000, true, true, art([0.9, 0.5, 0.3], [0.2, 0.3, 0.6], [1.0; 3])),
                item("Screenshot 2027-01-01 03.12.44.png", 412_000, false, true, art([0.2, 0.6, 0.4], [0.8, 0.9, 0.7], [1.0; 3])),
                item("Thesis final (really).pdf", 8_100_000, false, false, None),
            ];
            i.set_link(now.clone());
            std::thread::sleep(std::time::Duration::from_millis(10));
            i.demo_quiet();
            shot(&mut i, "30-shelf", View::Open(Page::Phone));
            let text = |name: &str, kind, from_phone| crate::link::Item { kind, ..item(name, 60, from_phone, true, None) };
            let files = std::mem::take(&mut now.items);
            now.items.extend([
                text("https://github.com/youssef1timoumi/Madara", crate::link::Kind::Link, true),
                files[0].clone(),
                text("Milk, eggs, and the good bread from the corner", crate::link::Kind::Text, false),
            ]);
            i.set_link(now.clone());
            shot(&mut i, "34-texts", View::Open(Page::Phone));
            now.items = files;
            now.here = false;
            now.coming = Some(("a".into(), 0.42));
            i.set_link(now.clone());
            shot(&mut i, "31-coming", View::Open(Page::Phone));
            i.show(View::Pill);
            i.deal_file(&now.items[0], 3);
            i.show(View::Peek(Peek::File));
            std::thread::sleep(std::time::Duration::from_millis(900));
            shot(&mut i, "32-file", View::Peek(Peek::File));
            shot(&mut i, "30-shelf-2", View::Open(Page::Phone));
            i.demo_press(Act::Link);
            shot(&mut i, "33-code-again", View::Open(Page::Phone));
            i.demo_press(Act::Link);
        }
        shot(&mut i, "8-song", View::Peek(Peek::Song));
        shot(&mut i, "9-volume", View::Peek(Peek::Volume));
        shot(&mut i, "10-power", View::Peek(Peek::Power));
    }
    Ok(())
}

/// The lyrics as they move from one line to the next, at rest and in the player, drawn the
/// way the app does. A bell rings on the way.
fn film(i: &mut Island, name: &str) {
    for (kind, view) in [("open", View::Open(Page::Music)), ("rest", View::Pill)] {
        i.show(view);
        i.settle();
        i.frame();
        let start = Instant::now();
        let (mut shots, mut words, mut spent) = (0, 0, 0.0);
        while start.elapsed().as_secs_f32() < 7.5 {
            if kind == "rest" && shots == 45 {
                i.ring();
            }
            let before = Instant::now();
            if i.frame().is_none() && i.frame_words().is_some() {
                words += 1;
                spent += before.elapsed().as_secs_f32() * 1000.0;
            }
            if start.elapsed().as_secs_f32() > shots as f32 * 0.075 {
                save(&format!("{name}-{kind}-{shots:03}.bmp"), &i.p);
                shots += 1;
            }
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        println!("{name} {kind}: {words} frames of words, {:.2} ms each", spent / words.max(1) as f32);
    }
}

/// Over a gray, like a window behind it.
fn save(path: &str, p: &Painter) {
    let (w, h) = (p.size.0 as usize, p.size.1 as usize);
    let px = unsafe { std::slice::from_raw_parts(p.bits, w * h * 4) };
    let mut out = Vec::with_capacity(54 + px.len());
    out.extend(b"BM");
    for v in [54 + px.len() as u32, 0, 54, 40, w as u32, (h as i32).wrapping_neg() as u32, 1 | 32 << 16] {
        out.extend(v.to_le_bytes());
    }
    out.extend([0; 24]);
    for c in px.as_chunks::<4>().0 {
        let over = |v: u8, back: u32| (v as u32 + back * (255 - c[3] as u32) / 255).min(255) as u8;
        out.extend([over(c[0], 150), over(c[1], 132), over(c[2], 120), 255]);
    }
    std::fs::write(path, out).unwrap();
}
