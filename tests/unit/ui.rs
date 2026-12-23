use super::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

thread_local! {
    pub(crate) static CABLE_SELECT: RefCell<BTreeMap<cable::Cable,Rect>> = Default::default();
    pub(crate) static BALANCE_BAR: Cell<Rect> = Default::default();
    pub(crate) static COLOR_SWATCH: Cell<Rect> = Default::default();
    pub(crate) static ADD_INPUT: Cell<Rect> = Default::default();
    pub(crate) static MIC_GATE: Cell<Rect> = Default::default();
    pub(crate) static MIC_SEND: Cell<Rect> = Default::default();
    pub(crate) static STREAM_TOGGLE: Cell<Rect> = Default::default();
    pub(crate) static ADD_OUTPUT: Cell<Rect> = Default::default();
    pub(crate) static SELECT_TRACKS: Cell<Rect> = Default::default();
    pub(crate) static SELECT_ALL: Cell<Rect> = Default::default();
    pub(crate) static DELETE_SELECTED: Cell<Rect> = Default::default();
    pub(crate) static DELETE_TRACK: Cell<Rect> = Default::default();
    pub(crate) static SIDEBAR_TRACKS: RefCell<BTreeMap<usize, Rect>> = Default::default();
    pub(crate) static HITS: RefCell<[Rect; 7]> = Default::default();
    pub(crate) static ENGINE_HITS: Cell<[Rect; 3]> = Default::default();
    pub(crate) static MIC_SELECTOR: Cell<Rect> = Default::default();
    pub(crate) static MIC_CAPTURE: Cell<Rect> = Default::default();
    pub(crate) static ICON_HITS: RefCell<[Rect; 2]> = Default::default();
    pub(crate) static NAV_HITS: RefCell<[Rect; 2]> = Default::default();
    pub(crate) static PORTS: RefCell<[Rect; 6]> = Default::default();
    pub(crate) static NEXT: Cell<Rect> = Default::default();
    pub(crate) static QUICK: Cell<Rect> = Default::default();
    pub(crate) static FIRST_BINDING: Cell<Rect> = Default::default();
}

pub(crate) fn test_mixer(path: PathBuf) -> Mixer {
    Mixer {
        startup: Default::default(),
        cfg: Config::default(),
        nav: Navigation::default(),
        log: Default::default(),
        tray: None,
        tray_failed: false,
        desktop: Default::default(),
        updates: Default::default(),
        confirm: false,
        settings_search: String::new(),
        #[cfg(windows)]
        cable_name: String::new(),
        #[cfg(not(target_os = "linux"))]
        start_hidden: false,
        plugins: vec![],
        pending_link: None,
        save_for: None,
        add_for: None,
        name: String::new(),
        scene: String::new(),
        path,
        error: String::new(),
        state: Default::default(),
        levels: vec![0; 7],
        poll: Instant::now() + Duration::from_secs(300),
        autostart: false,
        child: None,
    }
}

#[test]
fn language_changes_apply_to_settings_and_first_run() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = test_mixer(dir.path().join("mixer.json"));
    let mut ctx = cpui::Context::new(app.cfg.themes().0);
    let mut screen = cpui::Offscreen::new(940., 560., 1.).unwrap();
    for (code, label) in [("zh-Hant", "設定"), ("ja", "設定"), ("ko", "설정")] {
        let before = app.cfg.clone();
        app.cfg.language = code.into();
        app.persist(&before).unwrap();
        assert_eq!(load(&app.path).unwrap().language, code);
        assert_eq!(t("设置"), label);
        for (page, tab, name) in [(7, 0, "settings"), (7, 1, "devices"), (0, 0, "mixer")] {
            app.nav.current.page = page;
            app.nav.current.tab = tab;
            for _ in 0..3 {
                ctx.frame(&mut screen, &mut app);
            }
            snapshot(&screen, &format!("{code}-{name}"));
        }
        app.cfg.setup_done = false;
        app.startup = startup::Startup::new(&app.cfg, true);
        for _ in 0..3 {
            ctx.frame(&mut screen, &mut app);
        }
        assert!(NEXT.get().w > 0.);
        snapshot(&screen, &format!("{code}-guide"));
        app.startup = Default::default();
    }
}

#[test]
fn quit_can_be_cancelled_then_confirmed_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = test_mixer(dir.path().join("mixer.json"));
    app.cfg.running = true;
    app.cfg.setup_done = true;
    save(&app.path, &app.cfg).unwrap();
    let mut ctx = cpui::Context::new(app.cfg.themes().1);
    let mut screen = cpui::Offscreen::new(940., 560., 1.).unwrap();
    ctx.frame(&mut screen, &mut app);
    for _ in 0..2 {
        assert!(!app.close_requested(cpui::Window::MAIN));
        assert!(!ctx.frame(&mut screen, &mut app).quit);
    }
    ctx.input.push_key(cpui::Key::Escape);
    assert!(!ctx.frame(&mut screen, &mut app).quit);
    assert!(load(&app.path).unwrap().running);
    assert!(!app.close_requested(cpui::Window::MAIN));
    for _ in 0..3 {
        assert!(!ctx.frame(&mut screen, &mut app).quit);
    }
    snapshot(&screen, "exit");
    ctx.input.push_key(cpui::Key::Tab);
    ctx.frame(&mut screen, &mut app);
    ctx.input.push_key(cpui::Key::Enter);
    assert!(ctx.frame(&mut screen, &mut app).quit);
    assert!(!load(&app.path).unwrap().running);
}

#[test]
fn channel_colors_and_balance_follow_card_order() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = test_mixer(dir.path().join("mixer.json"));
    app.cfg.language = "zh".into();
    app.cfg.track_colors.insert(2, 0x53ccba);
    app.cfg.balances[0].balance = 8;
    let mut ctx = cpui::Context::new(app.cfg.themes().1);
    let mut screen = cpui::Offscreen::new(940., 560., 1.).unwrap();
    for _ in 0..3 {
        ctx.frame(&mut screen, &mut app);
    }
    let game = HITS.with_borrow(|h| h[1]);
    ctx.input.pointer = Some((game.x + 20., game.y + 10.));
    ctx.input.secondary = true;
    for _ in 0..3 {
        ctx.frame(&mut screen, &mut app);
    }
    snapshot(&screen, "color-menu");
    let swatch = COLOR_SWATCH.get();
    assert!(swatch.w > 0.);
    ctx.input.pointer = Some((swatch.x + 10., swatch.y + 12.));
    for down in [true, false] {
        ctx.input.down = down;
        ctx.input.pressed = down;
        ctx.input.released = !down;
        ctx.frame(&mut screen, &mut app);
    }
    assert_eq!(
        load(&app.path).unwrap().track_colors[&1],
        panels::ACCENTS[1]
    );
    ctx.input.pointer = None;
    ctx.input.push_key(cpui::Key::Escape);
    ctx.frame(&mut screen, &mut app);
    let mut ctx = cpui::Context::new(app.cfg.themes().1);
    for reverse in [false, true] {
        if reverse {
            app.cfg.move_card(2, 1);
        }
        for _ in 0..3 {
            ctx.frame(&mut screen, &mut app);
        }
        snapshot(&screen, if reverse { "colors-reverse" } else { "colors" });
        let bar = BALANCE_BAR.get();
        let y = (bar.y + bar.h / 2.) as usize;
        let pixels = screen.snapshot();
        let pixel = |part: f32| pixels.pixels[y * 940 + (bar.x + bar.w * part) as usize] & 0xffffff;
        assert_eq!(pixel(0.2), app.cfg.track_colors[&app.cfg.order[1]]);
        assert_eq!(pixel(0.8), app.cfg.track_colors[&app.cfg.order[2]]);
        assert_eq!(app.cfg.balances[0].balance, 8);
        if reverse {
            ctx.input.pointer = Some((bar.x + bar.w * 0.75, bar.y + bar.h * 0.5));
            ctx.input.down = true;
            ctx.input.pressed = true;
            ctx.frame(&mut screen, &mut app);
            assert!(app.cfg.balances[0].balance > 40);
            assert!(dsp::balance(&app.cfg, 2) > dsp::balance(&app.cfg, 1));
        }
    }
}

#[test]
fn render_pages() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = test_mixer(dir.path().join("mixer.json"));
    app.cfg.chains[5] = preset(1);
    app.cfg
        .track_colors
        .extend([(1, 0xfc772d), (2, 0x39b974), (3, 0x956fff), (5, 0xe76fa2)]);
    app.state.apps.insert("sample".into(), "Player".into());
    app.state
        .inputs
        .push(("mic".into(), "USB Microphone".into()));
    app.cfg.mic.devices.insert("mic".into());
    app.cfg.running = true;
    app.state.active.insert("0".into());
    let mut ctx = cpui::Context::new(app.cfg.themes().1);
    app.state.playing = true;
    ctx.set_title_bar_insets(cpui::TitleBarInsets::new(80., 0., 32.));
    let mut screen = cpui::Offscreen::new(940., 560., 1.).unwrap();
    ctx.frame(&mut screen, &mut app);
    ctx.frame(&mut screen, &mut app);
    for (src, dst) in [(6, 3), (1, 2), (0, 3), (3, 0)] {
        let [a, b] = HITS.with_borrow(|h| [h[src], h[dst]]);
        let start = (a.x + a.w * 0.5, a.y + a.h * 0.5);
        let end = (b.x + b.w * 0.5, b.y + b.h * 0.5);
        for (pos, down, press, release) in [
            (start, true, true, false),
            ((start.0 + 15., start.1), true, false, false),
            (end, true, false, false),
            (end, false, false, true),
            (end, false, false, false),
        ] {
            ctx.input.pointer = Some(pos);
            ctx.input.down = down;
            ctx.input.pressed = press;
            ctx.input.released = release;
            ctx.frame(&mut screen, &mut app);
        }
        if src == 6 {
            assert_eq!(app.cfg.apps.get("sample"), Some(&3), "{a:?} {b:?}");
        } else {
            assert_eq!(app.cfg.order, [0, 2, 1, 3, 4, 5], "{a:?} {b:?}");
        }
    }
    app.nav.current.page = 1;
    ctx.input
        .push_shortcut(cpui::Shortcut::command('s').shift());
    ctx.frame(&mut screen, &mut app);
    assert!(app.cfg.collapsed);
    assert!(load(&app.path).unwrap().collapsed);
    ctx.input.pointer = Some((if cfg!(windows) { 125. } else { 100. }, 23.));
    for down in [true, false] {
        ctx.input.down = down;
        ctx.input.pressed = down;
        ctx.input.released = !down;
        ctx.frame(&mut screen, &mut app);
    }
    assert!(!app.cfg.collapsed);
    assert_eq!(app.nav.current.page, 1);
    ctx.input.pointer = None;
    for collapsed in [false, true] {
        let (light, dark) = app.cfg.themes();
        let mut ctx = cpui::Context::new(if collapsed { dark } else { light });
        ctx.set_title_bar_insets(cpui::TitleBarInsets::new(80., 0., 32.));
        app.cfg.collapsed = collapsed;
        app.cfg.language = if collapsed { "en" } else { "zh" }.to_owned();
        for p in 0..10 {
            app.nav.current.page = p.min(7);
            if p >= 8 {
                app.nav.current.page = 0;
                app.nav.current.tab = p - 7;
            } else {
                app.nav.current.tab = 0;
            }
            ctx.frame(&mut screen, &mut app);
            if p == 0 {
                ctx.frame(&mut screen, &mut app);
                let master = HITS.with_borrow(|h| h[0]);
                if collapsed {
                    assert!(master.x < 32. && master.w > 125., "{master:?}");
                } else {
                    assert!(master.x > f32::from(FULL), "{master:?}");
                }
            }
            snapshot(&screen, &format!("{collapsed}-{p}"));
        }
    }
    fn click(ctx: &mut cpui::Context, screen: &mut cpui::Offscreen, app: &mut Mixer, r: Rect) {
        assert!(r.w > 0. && r.h > 0., "{r:?}");
        ctx.input.pointer = Some((r.x + r.w / 2., r.y + r.h / 2.));
        for down in [true, false] {
            ctx.input.down = down;
            ctx.input.pressed = down;
            ctx.input.released = !down;
            ctx.frame(screen, app);
        }
        ctx.input.pointer = None;
        ctx.frame(screen, app);
        ctx.frame(screen, app);
    }
    app.cfg.language = "zh".into();
    app.cfg.collapsed = false;
    app.nav.current.page = 5;
    app.nav.current.tab = 0;
    app.state
        .inputs
        .push(("second".into(), "MacBook Pro 麦克风".into()));
    app.state
        .active
        .extend(["mic:mic".into(), "virtual".into()]);
    #[cfg(target_os = "macos")]
    {
        app.state.mic_authorized = true;
    }
    fs::write(dir.path().join("levels"), [0, 0, 0, 0, 0, 38, 54]).unwrap();
    ctx.frame(&mut screen, &mut app);
    ctx.frame(&mut screen, &mut app);
    assert!(ADD_INPUT.get().x > 120. && ADD_OUTPUT.get().x > 120.);
    assert!(ADD_INPUT.get().y < SIDEBAR_TRACKS.with_borrow(|h| h[&5].y));
    app.cfg.chains[5].push(Effect {
        plugin: None,
        kind: 1,
        enabled: true,
        amount: 69,
    });
    fs::write(dir.path().join("levels"), [0, 0, 0, 0, 0, 0, 14]).unwrap();
    ctx.frame(&mut screen, &mut app);
    ctx.frame(&mut screen, &mut app);
    snapshot(&screen, "mic-gate");
    click(&mut ctx, &mut screen, &mut app, MIC_GATE.get());
    assert!(
        !app.cfg.chains[5].last().unwrap().enabled,
        "gate {:?}, capture {:?}",
        MIC_GATE.get(),
        MIC_CAPTURE.get()
    );
    assert!(!load(&app.path).unwrap().chains[5].last().unwrap().enabled);
    app.cfg.chains[5].pop();
    ctx.frame(&mut screen, &mut app);
    let input = MIC_SELECTOR.get();
    click(&mut ctx, &mut screen, &mut app, input);
    snapshot(&screen, "mic-open");
    let second = Rect::new(input.x + 20., input.y + input.h + 44., 10., 10.);
    click(&mut ctx, &mut screen, &mut app, second);
    assert!(app.cfg.mic.devices.contains("second"));
    click(
        &mut ctx,
        &mut screen,
        &mut app,
        Rect::new(460., 130., 10., 10.),
    );
    click(&mut ctx, &mut screen, &mut app, MIC_CAPTURE.get());
    assert!(load(&app.path).unwrap().mic.muted);
    assert!(app.cfg.running);
    click(&mut ctx, &mut screen, &mut app, MIC_CAPTURE.get());
    assert!(!app.cfg.mic.muted);
    if std::env::var_os("AUDIO_UI_SNAPSHOTS").is_some() {
        std::thread::sleep(Duration::from_millis(180));
        fs::write(dir.path().join("levels"), [0, 0, 0, 0, 0, 38, 54]).unwrap();
    }
    ctx.frame(&mut screen, &mut app);
    ctx.frame(&mut screen, &mut app);
    snapshot(&screen, "multi-mic");
    assert_eq!(app.cfg.mic.devices.len(), 2);
    app.cfg.mic.devices.remove("second");
    app.state.inputs.pop();
    app.state.active.remove("mic:mic");
    app.state.active.remove("virtual");
    app.nav.current.page = 7;
    for tab in 0..4 {
        app.nav.current.tab = tab;
        ctx.frame(&mut screen, &mut app);
        ctx.frame(&mut screen, &mut app);
        snapshot(&screen, &format!("settings-{tab}"));
    }
    for (page, tab, name) in [(8, 0, "plugins"), (0, 2, "scenes"), (1, 0, "addfx")] {
        app.nav.current.page = page;
        app.nav.current.tab = tab;
        app.add_for = (page == 1).then_some(1);
        ctx.frame(&mut screen, &mut app);
        ctx.frame(&mut screen, &mut app);
        snapshot(&screen, name);
    }
    app.add_for = None;
    {
        use cable::Cable;
        app.nav.current.page = 6;
        for cable in [Cable::Standard, Cable::A] {
            app.state.cables.0.insert(
                cable,
                channels::Pair {
                    playback: format!("{}-play", cable.name()),
                    recording: format!("{}-rec", cable.name()),
                },
            );
        }
        app.cfg.cables.insert(Cable::A, Channel::Stream);
        app.state.bind_cables(&app.cfg);
        ctx.frame(&mut screen, &mut app);
        ctx.frame(&mut screen, &mut app);
        let select = CABLE_SELECT.with_borrow(|h| h[&Cable::Standard]);
        click(&mut ctx, &mut screen, &mut app, select);
        snapshot(&screen, "cable-roles");
        let mic_option = Rect::new(select.x + 6., select.y - 195., 20., 12.);
        click(&mut ctx, &mut screen, &mut app, mic_option);
        assert_eq!(
            app.cfg.cables.get(&Cable::Standard),
            Some(&Channel::Microphone)
        );
        assert_eq!(load(&app.path).unwrap().cables, app.cfg.cables);
        app.state.channels.0.clear();
        app.state.bind_cables(&app.cfg);
        ctx.frame(&mut screen, &mut app);
        if std::env::var_os("AUDIO_UI_SNAPSHOTS").is_some() {
            std::thread::sleep(Duration::from_millis(220));
            ctx.frame(&mut screen, &mut app);
        }
        snapshot(&screen, "cable-output");
        app.cfg.cables.clear();
        app.state.cables.0.clear();
        app.state.cable_mode = false;
        app.state.channels.0.clear();
    }
    app.nav = Navigation::default();
    app.cfg.collapsed = false;
    app.cfg.language = "zh".into();
    app.cfg.order = (0..6).collect();
    app.cfg.balances[0].balance = 30;
    let mut theme = app.cfg.themes().1;
    theme.motion = 0.;
    let mut ctx = cpui::Context::new(theme);
    ctx.set_title_bar_insets(cpui::TitleBarInsets::new(80., 0., 32.));
    ctx.frame(&mut screen, &mut app);
    ctx.frame(&mut screen, &mut app);
    let [a, b] = PORTS.with_borrow(|h| [h[3], h[4]]);
    for (pos, down, press) in [
        ((a.x + a.w / 2., a.y + 9.), true, true),
        ((a.x + a.w / 2. + 18., a.y + 9.), true, false),
        ((b.x + b.w / 2., b.y + 9.), true, false),
        ((b.x + b.w / 2., b.y + 9.), false, false),
    ] {
        ctx.input.pointer = Some(pos);
        ctx.input.down = down;
        ctx.input.pressed = press;
        ctx.input.released = !down;
        ctx.frame(&mut screen, &mut app);
        if down && !press {
            snapshot(&screen, "cable");
        }
    }
    ctx.input.pointer = None;
    assert_eq!(app.cfg.balances.len(), 2);
    assert_eq!(app.cfg.balances[1].pair, [3, 4]);
    ctx.input.push_key(cpui::Key::Escape);
    ctx.frame(&mut screen, &mut app);
    ctx.frame(&mut screen, &mut app);
    snapshot(&screen, "groups");
    let quick = QUICK.get();
    click(&mut ctx, &mut screen, &mut app, quick);
    assert_eq!(app.nav.current.page, 0);
    snapshot(&screen, "quick");
    let key = cpui::Shortcut::command('1').shift();
    click(&mut ctx, &mut screen, &mut app, FIRST_BINDING.get());
    ctx.input.push_shortcut(key);
    ctx.frame(&mut screen, &mut app);
    assert_eq!(app.cfg.shortcuts[0], key.to_text().unwrap());
    assert_eq!(app.cfg.outputs[0].level[0], 100);
    ctx.input.push_key(cpui::Key::Escape);
    ctx.frame(&mut screen, &mut app);
    ctx.frame(&mut screen, &mut app);
    ctx.input.push_shortcut(key);
    ctx.frame(&mut screen, &mut app);
    assert_eq!(app.cfg.outputs[0].level[0], 95);
    assert_eq!(app.cfg.stream.level[0], 100);
    click(&mut ctx, &mut screen, &mut app, HITS.with_borrow(|h| h[1]));
    assert_eq!(app.nav.current.page, 1);
    click(
        &mut ctx,
        &mut screen,
        &mut app,
        ICON_HITS.with_borrow(|h| h[0]),
    );
    snapshot(&screen, "icons");
    click(
        &mut ctx,
        &mut screen,
        &mut app,
        ICON_HITS.with_borrow(|h| h[1]),
    );
    assert_eq!(load(&app.path).unwrap().track_icon(1), I::Star);
    for (button, page) in [(0, 0), (1, 1), (0, 0)] {
        click(
            &mut ctx,
            &mut screen,
            &mut app,
            NAV_HITS.with_borrow(|h| h[button]),
        );
        assert_eq!(app.nav.current.page, page);
    }
    for (x, down, press) in [
        (f32::from(FULL) + 2., true, true),
        (88., true, false),
        (88., false, false),
    ] {
        ctx.input.pointer = Some((x, 248.));
        ctx.input.down = down;
        ctx.input.pressed = press;
        ctx.input.released = !down;
        ctx.frame(&mut screen, &mut app);
    }
    assert_eq!(app.cfg.sidebar_width, RAIL as u16);
    assert_eq!(load(&app.path).unwrap().sidebar_width, RAIL as u16);
    ctx.input.pointer = None;
    ctx.frame(&mut screen, &mut app);
    ctx.frame(&mut screen, &mut app);
    snapshot(&screen, "rail");
    let switch = STREAM_TOGGLE.get();
    click(&mut ctx, &mut screen, &mut app, switch);
    assert!(app.cfg.stream.connected());
    snapshot(&screen, "stream-on");
    let monitor = app.cfg.outputs[0].mute[5];
    assert!(app.cfg.stream.mute[5]);
    click(&mut ctx, &mut screen, &mut app, MIC_SEND.get());
    assert!(!load(&app.path).unwrap().stream.mute[5]);
    assert_eq!(monitor, app.cfg.outputs[0].mute[5]);
    click(&mut ctx, &mut screen, &mut app, MIC_SEND.get());
    assert!(app.cfg.stream.mute[5]);
    click(&mut ctx, &mut screen, &mut app, switch);
    assert!(!app.cfg.stream.enabled);
    assert_eq!(
        load(&app.path).unwrap().stream.device,
        Channel::Stream.name()
    );
    click(&mut ctx, &mut screen, &mut app, ADD_OUTPUT.get());
    assert_eq!(app.nav.current.page, track_page(6));
    let added = load(&app.path).unwrap();
    assert_eq!(added.custom.len(), 1);
    assert!(added.system_tracks.is_empty());
    assert_eq!(added.channel(6), None);
    for _ in 1..10 {
        app.cfg.add_track();
    }
    app.nav.current.page = 6;
    ctx.input.pointer = Some((27., 230.));
    ctx.frame(&mut screen, &mut app);
    ctx.frame(&mut screen, &mut app);
    snapshot(&screen, "rail-many");
    let mic = app.cfg.add_microphone();
    app.cfg.system_tracks.insert(6, Channel::Custom01);
    app.nav.current.page = track_page(mic);
    ctx.frame(&mut screen, &mut app);
    ctx.frame(&mut screen, &mut app);
    snapshot(&screen, "extra-mic");
    app.nav.current.page = track_page(6);
    ctx.frame(&mut screen, &mut app);
    ctx.frame(&mut screen, &mut app);
    snapshot(&screen, "system-track");
    let item = SIDEBAR_TRACKS.with_borrow(|h| h[&mic]);
    ctx.input.pointer = Some((item.x + item.w / 2., item.y + item.h / 2.));
    ctx.input.secondary = true;
    ctx.frame(&mut screen, &mut app);
    ctx.frame(&mut screen, &mut app);
    snapshot(&screen, "track-menu");
    click(&mut ctx, &mut screen, &mut app, DELETE_TRACK.get());
    assert_eq!(app.cfg.mic_tracks().count(), 1);
    assert_eq!(app.cfg.channel(6), Some(Channel::Custom01));
    app.cfg.add_microphone();
    app.nav.current.page = 0;
    ctx.input.pointer = None;
    ctx.frame(&mut screen, &mut app);
    ctx.frame(&mut screen, &mut app);
    click(&mut ctx, &mut screen, &mut app, SELECT_TRACKS.get());
    assert!(app.nav.selection.as_ref().unwrap().is_empty());
    click(&mut ctx, &mut screen, &mut app, SELECT_ALL.get());
    assert_eq!(app.nav.selection.as_ref().unwrap().len(), 11);
    snapshot(&screen, "batch-delete");
    click(&mut ctx, &mut screen, &mut app, DELETE_SELECTED.get());
    assert!(app.nav.selection.is_none());
    assert_eq!(app.cfg.mic_tracks().count(), 1);
    assert!(app.cfg.system_tracks.is_empty());
    assert_eq!(load(&app.path).unwrap().chains.len(), 6);
    let [a, b] = SIDEBAR_TRACKS.with_borrow(|h| [h[&1], h[&2]]);
    for (r, down, press) in [
        (a, true, true),
        (b, true, false),
        (b, true, false),
        (b, false, false),
    ] {
        ctx.input.pointer = Some((r.x + r.w / 2., r.y + r.h / 2.));
        ctx.input.down = down;
        ctx.input.pressed = press;
        ctx.input.released = !down;
        ctx.frame(&mut screen, &mut app);
    }
    assert_eq!(app.cfg.order, [0, 2, 1, 3, 4, 5], "{a:?} {b:?}");
    ctx.input.pointer = None;
    let check_power = || {
        let [status, power, log] = ENGINE_HITS.get();
        assert!(status.x + status.w <= power.x && power.x + power.w <= log.x);
        assert!(power.y >= 0. && power.y + power.h <= 46.);
        assert_eq!((power.y, power.h), (status.y, status.h));
        assert_eq!(power.w, power.h);
        power
    };
    click(&mut ctx, &mut screen, &mut app, check_power());
    assert!(!app.cfg.running);
    assert!(!load(&app.path).unwrap().running);
    snapshot(&screen, "stopped");
    app.nav.current.page = 7;
    #[cfg(target_os = "macos")]
    {
        app.state.playing = false;
        app.settings_search = "清理".into();
        ctx.frame(&mut screen, &mut app);
        ctx.frame(&mut screen, &mut app);
        assert_eq!(app.nav.current.tab, 1);
        app.settings_search.clear();
        app.cfg.sidebar_width = FULL;
        ctx.frame(&mut screen, &mut app);
        ctx.frame(&mut screen, &mut app);
        snapshot(&screen, "cleanup");
        app.state.playing = true;
        app.nav.current.tab = 0;
    }
    ctx.frame(&mut screen, &mut app);
    click(&mut ctx, &mut screen, &mut app, check_power());
    assert!(app.cfg.running);
    assert!(load(&app.path).unwrap().running);
    app.nav.current.page = 0;
    ctx.frame(&mut screen, &mut app);
    click(&mut ctx, &mut screen, &mut app, ENGINE_HITS.get()[0]);
    snapshot(&screen, "status");
    assert!(app.cfg.running);
    ctx.input.push_key(cpui::Key::Escape);
    ctx.frame(&mut screen, &mut app);
    ctx.frame(&mut screen, &mut app);
    let journal = dir.path().join("audio.log");
    fs::write(&journal,"2026-12-22 10:00:00.123Z INFO  engine:101 engine | connected 0 Output(USB)\n2026-12-22 10:00:00.456Z DEBUG engine:101 audio | 48000 Hz 2 ch\n").unwrap();
    click(&mut ctx, &mut screen, &mut app, ENGINE_HITS.get()[2]);
    snapshot(&screen, "logs");
    ctx.input.push_key(cpui::Key::Escape);
    ctx.frame(&mut screen, &mut app);
    app.cfg.setup_done = false;
    app.cfg.running = false;
    app.cfg.mic.devices.clear();
    app.state.default_device = "out".into();
    app.state.outputs.push(("out".into(), "Headphones".into()));
    app.startup = startup::Startup::new(&app.cfg, true);
    for stage in 0..3 {
        ctx.frame(&mut screen, &mut app);
        ctx.frame(&mut screen, &mut app);
        snapshot(&screen, &format!("setup-{stage}"));
        click(&mut ctx, &mut screen, &mut app, NEXT.get());
    }
    assert!(app.startup.guide.is_none());
    assert!(load(&app.path).unwrap().setup_done);
    assert!(!app.cfg.running && app.cfg.mic.devices.is_empty());
    app.cfg.language = "en".into();
    app.cfg.setup_done = false;
    app.cfg.mic.devices.insert("mic".into());
    let mut ctx = cpui::Context::new(app.cfg.themes().0);
    app.startup = startup::Startup::new(&app.cfg, false);
    app.startup.preview(0.58);
    ctx.frame(&mut screen, &mut app);
    ctx.frame(&mut screen, &mut app);
    snapshot(&screen, "splash");
    ctx.input.push_key(cpui::Key::Escape);
    ctx.frame(&mut screen, &mut app);
    ctx.frame(&mut screen, &mut app);
    click(&mut ctx, &mut screen, &mut app, NEXT.get());
    snapshot(&screen, "setup-en");
}
fn snapshot(screen: &cpui::Offscreen, name: &str) {
    if let Ok(dir) = std::env::var("AUDIO_UI_SNAPSHOTS") {
        fs::create_dir_all(&dir).unwrap();
        let bytes: Vec<_> = screen
            .snapshot()
            .pixels
            .iter()
            .copied()
            .flat_map(u32::to_le_bytes)
            .collect();
        fs::write(Path::new(&dir).join(format!("{name}.bgra")), bytes).unwrap();
    }
}
