use super::*;
use crate::db::Database;

fn input(trigger: Trigger, actions: Vec<Action>) -> WorkflowInput {
    WorkflowInput { name: "W".into(), enabled: true, trigger, conditions: vec![], actions, cooldown_secs: 0 }
}

fn wf(id: &str, trigger: Trigger) -> Workflow {
    Workflow { id: id.into(), name: id.into(), enabled: true, trigger, conditions: vec![], actions: vec![Action::SaveReplay], cooldown_secs: 0, created_at: 0, updated_at: 0 }
}

fn chat(msg: &str, role: Role) -> Event {
    Event { kind: Some(EventKind::Chat), platform: "twitch".into(), user: "Ana".into(), role, message: msg.into(), ..Default::default() }
}

fn situation(vars: &HashMap<String, String>) -> Situation<'_> {
    Situation { live: true, scene_id: "s1", vars, minute_of_day: 12 * 60 }
}

#[test]
fn storage_round_trip_and_unique_names() {
    let db = Database::open_in_memory().unwrap();
    let c = db.conn();
    let mut i = input(Trigger::ChatCommand { command: "!BRB".into(), min_role: Role::Moderator }, vec![Action::SwitchScene { scene_id: "s2".into() }, Action::Wait { seconds: 1.5 }]);
    i.name = "Be right back".into();
    let w = create(c, &i).unwrap();
    assert_eq!(list(c).unwrap(), vec![w.clone()]);
    assert!(matches!(create(c, &i), Err(CoreError::Conflict(_))));
    i.cooldown_secs = 30;
    let w2 = update(c, &w.id, &i).unwrap();
    assert_eq!(w2.cooldown_secs, 30);
    assert!(!set_enabled(c, &w.id, false).unwrap().enabled);
    let v = serde_json::to_value(&w2).unwrap();
    assert_eq!(v["trigger"]["type"], "chatCommand");
    assert_eq!(v["trigger"]["minRole"], "moderator");
    assert_eq!(v["actions"][0]["sceneId"], "s2");
    delete(c, &w.id).unwrap();
    assert!(list(c).unwrap().is_empty());
}

#[test]
fn hotkeys_and_variables() {
    let db = Database::open_in_memory().unwrap();
    let c = db.conn();
    let mut i = input(Trigger::Hotkey { accelerator: "CommandOrControl+Shift+B".into() }, vec![Action::SaveReplay]);
    let w = create(c, &i).unwrap();
    assert_eq!(hotkey_owner(c, "commandorcontrol+shift+b", "").unwrap(), Some("W".into()));
    assert_eq!(hotkey_owner(c, "CommandOrControl+Shift+B", &w.id).unwrap(), None);
    i.trigger = Trigger::Hotkey { accelerator: "B".into() };
    assert!(i.validate().is_err(), "a hotkey needs a modifier");
    set_var(c, "deaths", "3").unwrap();
    set_var(c, "deaths", "4").unwrap();
    assert_eq!(vars(c).unwrap().get("deaths").map(String::as_str), Some("4"));
    assert!(set_var(c, "bad name", "1").is_err());
    delete_var(c, "deaths").unwrap();
    assert!(vars(c).unwrap().is_empty());
}

#[test]
fn validation_limits() {
    let ok = input(Trigger::StreamStarted, vec![Action::StartRecording]);
    assert!(ok.validate().is_ok());
    assert!(input(Trigger::StreamStarted, vec![]).validate().is_err(), "needs a step");
    assert!(input(Trigger::StreamStarted, vec![Action::SaveReplay; 51]).validate().is_err());
    assert!(input(Trigger::StreamStarted, vec![Action::Wait { seconds: 400.0 }, Action::Wait { seconds: 300.0 }]).validate().is_err(), "10 min of waits at most");
    assert!(input(Trigger::StreamStarted, vec![Action::Wait { seconds: 0.0 }]).validate().is_err());
    assert!(input(Trigger::ChatCommand { command: "two words".into(), min_role: Role::Everyone }, vec![Action::SaveReplay]).validate().is_err());
    assert!(input(Trigger::Interval { minutes: 0, only_when_live: false }, vec![Action::SaveReplay]).validate().is_err());
    assert!(input(Trigger::StreamStarted, vec![Action::SendChat { text: "x".repeat(501), platform: None }]).validate().is_err());
    assert!(input(Trigger::StreamStarted, vec![Action::SwitchScene { scene_id: String::new() }]).validate().is_err());
    let mut c = ok.clone();
    c.conditions = vec![Condition::TimeBetween { from: "25:00".into(), to: "02:00".into() }];
    assert!(c.validate().is_err());
    assert!(valid_accelerator("Ctrl+Alt+F9") && valid_accelerator("CommandOrControl+Shift+B"));
    assert!(!valid_accelerator("Ctrl+Shift") && !valid_accelerator("F9"));
}

#[test]
fn triggers_match_their_events() {
    let vars = HashMap::new();
    let s = situation(&vars);
    let mut g = Guard::default();
    let wfs = vec![
        wf("cmd", Trigger::ChatCommand { command: "brb".into(), min_role: Role::Moderator }),
        wf("kw", Trigger::ChatKeyword { text: "Hype".into(), min_role: Role::Everyone }),
        wf("bigcheer", Trigger::Activity { kind: ActivityKind::Cheer, min_amount: 500.0, contains: String::new() }),
        wf("scene", Trigger::SceneChanged { scene_id: Some("s2".into()) }),
        wf("key", Trigger::Hotkey { accelerator: "Ctrl+Shift+B".into() }),
        wf("hook", Trigger::Webhook),
    ];
    let ran = |g: &mut Guard, ev: &Event, t: i64| -> Vec<String> {
        let d = g.decide(&wfs, ev, &s, t);
        let ids: Vec<String> = d.iter().filter(|(_, d)| *d == Decision::Run).map(|(w, _)| w.id.clone()).collect();
        for id in &ids {
            let _ = g.finish(id);
        }
        ids
    };
    assert_eq!(ran(&mut g, &chat("!BRB now", Role::Moderator), 0), vec!["cmd"]);
    assert!(ran(&mut g, &chat("!brb", Role::Everyone), 1).is_empty(), "role too low");
    assert!(ran(&mut g, &chat("say !brb", Role::Moderator), 2).is_empty(), "command must come first");
    assert_eq!(ran(&mut g, &chat("so much hype", Role::Everyone), 3), vec!["kw"]);
    let cheer = |amount: &str| Event { kind: Some(EventKind::Activity(ActivityKind::Cheer)), amount: amount.into(), ..Default::default() };
    assert!(ran(&mut g, &cheer("100 bits"), 4).is_empty());
    assert_eq!(ran(&mut g, &cheer("1,000 bits"), 5), vec!["bigcheer"]);
    let scene = |id: &str| Event { kind: Some(EventKind::SceneChanged), scene_id: id.into(), ..Default::default() };
    assert!(ran(&mut g, &scene("s1"), 6).is_empty());
    assert_eq!(ran(&mut g, &scene("s2"), 7), vec!["scene"]);
    assert_eq!(ran(&mut g, &Event::new(EventKind::Hotkey("ctrl+shift+b".into())), 8), vec!["key"]);
    assert_eq!(ran(&mut g, &Event::new(EventKind::Webhook("hook".into())), 9), vec!["hook"]);
    assert!(ran(&mut g, &Event::new(EventKind::Webhook("other".into())), 10).is_empty());
    assert_eq!(ran(&mut g, &Event::new(EventKind::Manual("bigcheer".into())), 11), vec!["bigcheer"], "run now ignores the trigger");
}

#[test]
fn conditions() {
    let mut vars = HashMap::new();
    vars.insert("deaths".to_string(), "7".to_string());
    vars.insert("mode".to_string(), "Chill".to_string());
    let ev = chat("hi", Role::Everyone);
    let s = situation(&vars);
    let check = |c: Condition| conditions_hold(&[c], &ev, &s);
    assert!(check(Condition::Live { live: true }).is_ok());
    assert_eq!(check(Condition::Live { live: false }).unwrap_err(), "live");
    assert!(check(Condition::Scene { scene_id: "s1".into(), is: true }).is_ok());
    assert!(check(Condition::Scene { scene_id: "s1".into(), is: false }).is_err());
    assert!(check(Condition::Variable { name: "deaths".into(), op: Compare::Ge, value: "7".into() }).is_ok());
    assert!(check(Condition::Variable { name: "deaths".into(), op: Compare::Gt, value: "10".into() }).is_err());
    assert!(check(Condition::Variable { name: "mode".into(), op: Compare::Eq, value: "chill".into() }).is_ok());
    assert!(check(Condition::Variable { name: "mode".into(), op: Compare::Gt, value: "a".into() }).is_err(), "no ordering of text");
    assert!(check(Condition::Variable { name: "unset".into(), op: Compare::Eq, value: "".into() }).is_ok());
    assert!(check(Condition::TimeBetween { from: "11:00".into(), to: "13:00".into() }).is_ok());
    assert!(check(Condition::TimeBetween { from: "22:00".into(), to: "02:00".into() }).is_err());
    let night = Situation { minute_of_day: 23 * 60, ..situation(&vars) };
    assert!(conditions_hold(&[Condition::TimeBetween { from: "22:00".into(), to: "02:00".into() }], &ev, &night).is_ok(), "spans midnight");
    assert!(check(Condition::Platform { platform: "twitch".into() }).is_ok());
    assert!(check(Condition::Platform { platform: "kick".into() }).is_err());
}

#[test]
fn placeholders() {
    let mut vars = HashMap::new();
    vars.insert("deaths".to_string(), "3".to_string());
    let mut ev = chat("!so BigStreamer twitch.tv/big", Role::Moderator);
    ev.amount = "€5.00".into();
    ev.payload = serde_json::json!({ "donor": { "name": "Kim" }, "total": 12 });
    assert_eq!(fill("Go follow {1}! ({args})", &ev, &vars), "Go follow BigStreamer! (BigStreamer twitch.tv/big)");
    assert_eq!(fill("{user} on {platform}: {var.deaths} deaths, {amount} = {number}", &ev, &vars), "Ana on twitch: 3 deaths, €5.00 = 5");
    assert_eq!(fill("{payload.donor.name} gave {payload.total}{payload.missing}", &ev, &vars), "Kim gave 12");
    assert_eq!(fill("{unknown} and {", &ev, &vars), "{unknown} and {");
    assert_eq!(fill("{9}", &ev, &vars), "");
    assert_eq!(amount_number("for 3 months"), Some(3.0));
    assert_eq!(amount_number("1,234 viewers"), Some(1234.0));
    assert_eq!(amount_number("none"), None);
}

#[test]
fn safeguards() {
    let vars = HashMap::new();
    let s = situation(&vars);
    let mut g = Guard::default();
    let mut w = wf("a", Trigger::StreamStarted);
    w.cooldown_secs = 10;
    let wfs = vec![w];
    let ev = Event::new(EventKind::StreamStarted);
    assert_eq!(g.decide(&wfs, &ev, &s, 0)[0].1, Decision::Run);
    assert_eq!(g.decide(&wfs, &ev, &s, 100)[0].1, Decision::Skip("cooling down".into()), "cooldown applies to waiting triggers too");
    assert!(g.finish("a").is_none());
    assert_eq!(g.decide(&wfs, &ev, &s, 5_000)[0].1, Decision::Skip("cooling down".into()));
    assert_eq!(g.decide(&wfs, &ev, &s, 10_000)[0].1, Decision::Run);
    assert!(g.finish("a").is_none());
    // Without a cooldown, triggers during a run wait in line (up to 5).
    let q = vec![wf("q", Trigger::StreamStarted)];
    let mut g2 = Guard::default();
    assert_eq!(g2.decide(&q, &ev, &s, 0)[0].1, Decision::Run);
    for t in 1..=MAX_QUEUED as i64 {
        assert_eq!(g2.decide(&q, &ev, &s, t)[0].1, Decision::Queued);
    }
    assert!(matches!(&g2.decide(&q, &ev, &s, 9)[0].1, Decision::Skip(r) if r.contains("waiting")));
    for _ in 0..MAX_QUEUED {
        assert!(g2.finish("q").is_some(), "next waiting trigger");
        assert!(g2.is_running("q"));
    }
    assert!(g2.finish("q").is_none());
    assert!(!g2.is_running("q"));
    // Loops and chains.
    let looped = Event::new(EventKind::StreamStarted).caused_by(&Event::default(), "a");
    assert_eq!(g.decide(&wfs, &looped, &s, 30_000)[0].1, Decision::Skip("would trigger itself in a loop".into()));
    let mut deep = Event::new(EventKind::StreamStarted);
    deep.chain = vec!["x".into(), "y".into(), "z".into()];
    assert!(matches!(&g.decide(&wfs, &deep, &s, 30_000)[0].1, Decision::Skip(r) if r.contains("chain")));
    // Rate limit: 20 runs a minute.
    let fast = vec![wf("f", Trigger::StreamStarted)];
    let mut g = Guard::default();
    for t in 0..MAX_RUNS_PER_MINUTE as i64 {
        assert_eq!(g.decide(&fast, &ev, &s, t * 100)[0].1, Decision::Run);
        let _ = g.finish("f");
    }
    assert!(matches!(&g.decide(&fast, &ev, &s, 3_000)[0].1, Decision::Skip(r) if r.contains("last minute")));
    assert_eq!(g.decide(&fast, &ev, &s, 61_000)[0].1, Decision::Run, "window slides");
    // Disabled workflows only run from "Run now".
    let mut off = wf("off", Trigger::StreamStarted);
    off.enabled = false;
    let mut g = Guard::default();
    assert!(g.decide(std::slice::from_ref(&off), &ev, &s, 0).is_empty());
    assert_eq!(g.decide(&[off], &Event::new(EventKind::Manual("off".into())), &s, 0)[0].1, Decision::Run);
}

#[test]
fn intervals() {
    let mut g = Guard::default();
    let wfs = vec![wf("i", Trigger::Interval { minutes: 5, only_when_live: true }), wf("j", Trigger::Interval { minutes: 1, only_when_live: false })];
    assert!(g.due_intervals(&wfs, true, 0).is_empty(), "first check starts the clock");
    assert_eq!(g.due_intervals(&wfs, false, 60_000), vec!["j".to_string()]);
    assert_eq!(g.due_intervals(&wfs, false, 300_000), vec!["j".to_string()], "i skipped while offline");
    assert_eq!(g.due_intervals(&wfs, true, 600_000), vec!["i".to_string(), "j".to_string()]);
}

#[test]
fn voice_command_trigger() {
    let t = |p: &[&str]| Trigger::VoiceCommand { phrases: p.iter().map(|s| s.to_string()).collect() };
    assert!(input(t(&["death counter add {number}"]), vec![Action::SaveReplay]).validate().is_ok());
    assert!(input(t(&[]), vec![Action::SaveReplay]).validate().is_err());
    assert!(input(t(&["add 2"]), vec![Action::SaveReplay]).validate().is_err());
    let a = wf("a", t(&["be right back"]));
    let ev = Event { kind: Some(EventKind::Voice("a".into())), ..Default::default() };
    assert!(matches(&a.trigger, "a", &ev));
    assert!(!matches(&a.trigger, "b", &ev));
    let mut off = wf("b", t(&["start recording"]));
    off.enabled = false;
    let cmds = voice_commands(&[a, off, wf("c", Trigger::StreamStarted)]);
    assert_eq!(cmds.len(), 1);
    assert_eq!(cmds[0].workflow_id, "a");
}

fn run_record(seq: u64, outcome: Outcome) -> RunRecord {
    RunRecord {
        seq,
        at: seq as i64 * 1000,
        workflow_id: "w".into(),
        workflow_name: "Hydrate".into(),
        trigger: "Timer".into(),
        outcome,
        steps: vec![StepRecord { action: "Send chat".into(), ok: true, detail: String::new() }],
    }
}

#[test]
fn run_log_survives_reopening_and_keeps_the_newest() {
    let db = Database::open_in_memory().unwrap();
    let c = db.conn();
    for seq in 1..=(RUN_LOG_CAP as u64 + 5) {
        save_run(c, &run_record(seq, Outcome::Done)).unwrap();
    }
    let runs = load_runs(c).unwrap();
    assert_eq!(runs.len(), RUN_LOG_CAP);
    assert_eq!(runs.first().unwrap().seq, 6, "oldest dropped");
    assert_eq!(runs.last().unwrap().seq, RUN_LOG_CAP as u64 + 5);
    assert_eq!(runs[0].steps.len(), 1);

    // Updating a run replaces its outcome and steps.
    let mut r = run_record(500, Outcome::Running);
    save_run(c, &r).unwrap();
    r.outcome = Outcome::Failed { error: "boom".into() };
    r.steps.push(StepRecord { action: "Wait".into(), ok: false, detail: "x".into() });
    save_run(c, &r).unwrap();
    let last = load_runs(c).unwrap().pop().unwrap();
    assert_eq!(last.outcome, Outcome::Failed { error: "boom".into() });
    assert_eq!(last.steps.len(), 2);

    clear_runs(c).unwrap();
    assert!(load_runs(c).unwrap().is_empty());
}

#[test]
fn a_run_cut_off_by_closing_shows_as_failed() {
    let db = Database::open_in_memory().unwrap();
    save_run(db.conn(), &run_record(1, Outcome::Running)).unwrap();
    let r = load_runs(db.conn()).unwrap().pop().unwrap();
    assert_eq!(r.outcome, Outcome::Failed { error: "Rogue Studio closed before this run finished.".into() });
}

// ------------------------------------------------------- integrations (M10)

#[test]
fn heart_rate_fires_once_per_crossing() {
    let mut g = Guard::default();
    let mut wfs = vec![wf("high", Trigger::HeartRate { above: true, bpm: 140 }), wf("low", Trigger::HeartRate { above: false, bpm: 60 })];
    let mut seen = vec![];
    for bpm in [120, 139, 140, 150, 138, 141, 136, 140, 135, 142, 90, 60, 58, 63, 59, 65, 60] {
        for id in g.heart_rate(&wfs, bpm) {
            seen.push((id, bpm));
        }
    }
    // 138 and 136 are within the margin, so 141 and 140 after them don't fire again; 135 re-arms.
    assert_eq!(seen, vec![("high".into(), 140), ("high".into(), 142), ("low".into(), 60), ("low".into(), 60)]);
    wfs[0].enabled = false;
    assert!(g.heart_rate(&wfs, 80).is_empty());
    assert!(g.heart_rate(&wfs, 200).is_empty(), "turned off");
}

#[test]
fn activity_text_filter_finds_an_effect_by_name() {
    let creeper = wf("creeper", Trigger::Activity { kind: ActivityKind::CrowdControl, min_amount: 0.0, contains: " creeper ".into() });
    let ev = |amount: &str| Event { kind: Some(EventKind::Activity(ActivityKind::CrowdControl)), amount: amount.into(), ..Default::default() };
    assert!(matches(&creeper.trigger, "creeper", &ev("Spawn Creeper ×2")));
    assert!(!matches(&creeper.trigger, "creeper", &ev("Heal")));
    // Workflows saved before Milestone 10 have no `contains`.
    let old: Trigger = serde_json::from_value(serde_json::json!({ "type": "activity", "kind": "raid", "minAmount": 10.0 })).unwrap();
    assert_eq!(old, Trigger::Activity { kind: ActivityKind::Raid, min_amount: 10.0, contains: String::new() });
}

#[test]
fn streamer_bot_events_match_by_name() {
    let ev = |custom, name: &str| Event::new(EventKind::StreamerBot { custom, name: name.into() });
    let action = Trigger::StreamerBot { custom: false, name: "Hype".into() };
    assert!(matches(&action, "w", &ev(false, "hype")));
    assert!(!matches(&action, "w", &ev(true, "hype")));
    assert!(matches(&Trigger::StreamerBot { custom: true, name: String::new() }, "w", &ev(true, "anything")));
    assert!(input(Trigger::StreamerBot { custom: false, name: " ".into() }, vec![Action::SaveReplay]).validate().is_err());
}

#[test]
fn live_values_fill_and_decide() {
    let mut vars: HashMap<String, String> = [("deaths".to_string(), "3".to_string())].into();
    let ev = Event::default();
    assert_eq!(fill("{heartRate} bpm, {charityRaised}, {var.deaths}", &ev, &vars), "– bpm, –, 3");
    let high = [Condition::HeartRate { op: Compare::Ge, bpm: 120 }];
    assert_eq!(conditions_hold(&high, &ev, &situation(&vars)), Err("no heart rate".into()));
    vars.insert("@heartRate".into(), "118".into());
    assert_eq!(fill("{heartRate}", &ev, &vars), "118");
    assert_eq!(conditions_hold(&high, &ev, &situation(&vars)), Err("heart rate is 118".into()));
    vars.insert("@heartRate".into(), "121".into());
    assert_eq!(conditions_hold(&high, &ev, &situation(&vars)), Ok(()));
    // A user's variable can never pose as a live value.
    let db = Database::open_in_memory().unwrap();
    assert!(set_var(db.conn(), "@heartRate", "1").is_err());
}

#[test]
fn integration_steps_are_validated() {
    let abs = if cfg!(windows) { "C:\\s\\horn.mp3" } else { "/s/horn.mp3" };
    let ok = |a: Action| input(Trigger::StreamStarted, vec![a]).validate().is_ok();
    assert!(ok(Action::PlaySound { path: abs.into(), volume: 80, output: SoundOutput::Auto }));
    assert!(!ok(Action::PlaySound { path: "horn.mp3".into(), volume: 80, output: SoundOutput::Auto }), "full path only");
    assert!(!ok(Action::PlaySound { path: abs.replace("mp3", "exe"), volume: 80, output: SoundOutput::Auto }));
    assert!(!ok(Action::PlaySound { path: abs.into(), volume: 101, output: SoundOutput::Auto }));
    assert!(!ok(Action::ShowAlert { overlay_id: "o".into(), widget_id: "".into(), text: "hi".into() }));
    assert!(!ok(Action::DiscordMessage { text: " ".into(), mentions: false }));
    assert!(!ok(Action::VtubeExpression { file: "../x.json".into(), active: Toggle::On }));
    assert!(ok(Action::StreamerBotAction { action_id: "id".into(), name: "Hype".into(), args: [("who".to_string(), "{user}".to_string())].into() }));
    assert_eq!(Action::PlaySound { path: abs.into(), volume: 80, output: SoundOutput::Auto }.describe(), "Play horn.mp3");
}

#[test]
fn a_stream_deck_key_adds_no_link_to_the_chain() {
    let e = Event::new(EventKind::SceneChanged).caused_by(&Event::default(), "");
    assert!(e.chain.is_empty());
}
