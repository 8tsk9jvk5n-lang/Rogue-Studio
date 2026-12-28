use super::commands::CommandInput;
use super::giveaways::GiveawayInput;
use super::moderation::{FilterRule, ModAction};
use super::timers::TimerInput;
use super::*;
use crate::db::Database;

struct Seq(Vec<u64>);
impl Random for Seq {
    fn below(&mut self, n: u64) -> u64 {
        if self.0.is_empty() { 0 } else { self.0.remove(0) % n }
    }
}

fn msg(user: &str, role: Role, text: &str) -> ChatMessage {
    ChatMessage { platform: "twitch".into(), id: format!("m-{user}-{text}"), user_id: format!("u-{user}"), login: user.into(), display_name: user.to_uppercase(), role, text: text.into() }
}

fn cmd(name: &str, response: &str) -> CommandInput {
    CommandInput { name: name.into(), aliases: vec![], response: response.into(), permission: Role::Everyone, global_cooldown: 0, user_cooldown: 0, cooldown_per_platform: false, enabled: true }
}

fn says(a: &[BotAction]) -> Vec<String> {
    a.iter().filter_map(|x| if let BotAction::Say { text, .. } = x { Some(text.clone()) } else { None }).collect()
}

struct Rig {
    db: Database,
    bot: Bot,
    rnd: Seq,
    now: i64,
    live: bool,
}

impl Rig {
    fn new() -> Self {
        let db = Database::open_in_memory().unwrap();
        let bot = Bot::new(BotConfig::default(), 0);
        Rig { db, bot, rnd: Seq(vec![]), now: 0, live: true }
    }
    fn reload(&mut self) {
        self.bot.reload(BotConfig::load(self.db.conn()).unwrap());
    }
    fn send(&mut self, m: ChatMessage) -> Vec<BotAction> {
        let mut ctx = Context { now_ms: self.now, live: self.live, uptime_ms: Some(5_400_000), channel: "rogue", heart_rate: Some(97), random: &mut self.rnd };
        self.bot.handle(self.db.conn(), &m, &mut ctx).unwrap()
    }
    fn tick(&mut self) -> Vec<BotAction> {
        let mut ctx = Context { now_ms: self.now, live: self.live, uptime_ms: None, channel: "rogue", heart_rate: Some(97), random: &mut self.rnd };
        self.bot.tick(self.db.conn(), &mut ctx).unwrap()
    }
}

#[test]
fn commands_templates_permissions_and_cooldowns() {
    let mut r = Rig::new();
    let c = r.db.conn();
    commands::create(c, &CommandInput { aliases: vec!["!dc".into()], ..cmd("!Discord", "Join us, {user}: discord.gg/x (asked {count} times)") }).unwrap();
    commands::create(c, &cmd("hug", "{user} hugs {touser}! Roll: {random:1-6}. Up {uptime}. Args: {args}/{2}/{9}. {unknown} {heartRate}")).unwrap();
    commands::create(c, &CommandInput { permission: Role::Moderator, ..cmd("secret", "mods only") }).unwrap();
    commands::create(c, &CommandInput { global_cooldown: 30, user_cooldown: 60, ..cmd("slow", "slow") }).unwrap();
    commands::create(c, &CommandInput { global_cooldown: 30, cooldown_per_platform: true, ..cmd("each", "each") }).unwrap();
    assert_eq!(commands::create(c, &cmd("other", "x")).map(|_| ()).ok(), Some(()));
    assert_eq!(commands::create(c, &CommandInput { aliases: vec!["discord".into()], ..cmd("x2", "x") }).unwrap_err().code(), "conflict");
    assert_eq!(commands::create(c, &cmd("bad name", "x")).unwrap_err().code(), "validation");
    r.reload();

    assert_eq!(says(&r.send(msg("ana", Role::Everyone, "!discord"))), ["Join us, ANA: discord.gg/x (asked 1 times)"]);
    assert_eq!(says(&r.send(msg("bo", Role::Everyone, "  !DC  "))), ["Join us, BO: discord.gg/x (asked 2 times)"], "alias, case and spaces");
    r.rnd = Seq(vec![3]);
    assert_eq!(says(&r.send(msg("ana", Role::Everyone, "!hug @bo two"))), ["ANA hugs bo! Roll: 4. Up 1h 30m. Args: @bo two/two/. {unknown} 97"]);
    assert!(says(&r.send(msg("ana", Role::Everyone, "!secret"))).is_empty(), "below permission");
    assert_eq!(says(&r.send(msg("mod", Role::Moderator, "!secret"))), ["mods only"]);
    assert!(r.send(msg("ana", Role::Everyone, "discord")).is_empty(), "needs the !");

    assert_eq!(says(&r.send(msg("ana", Role::Everyone, "!slow"))).len(), 1);
    r.now = 10_000;
    assert!(says(&r.send(msg("bo", Role::Everyone, "!slow"))).is_empty(), "global cooldown");
    assert_eq!(says(&r.send(msg("mod", Role::Moderator, "!slow"))).len(), 1, "moderators skip cooldowns");
    r.now = 41_000;
    assert_eq!(says(&r.send(msg("bo", Role::Everyone, "!slow"))).len(), 1);
    r.now = 50_000;
    assert!(says(&r.send(msg("ana", Role::Everyone, "!slow"))).is_empty(), "ana's own 60 s cooldown");
    r.now = 71_000;
    assert_eq!(says(&r.send(msg("ana", Role::Everyone, "!slow"))).len(), 1);

    // A shared cooldown blocks other platforms; a per-platform one doesn't.
    let on = |platform: &str, user: &str, text: &str| ChatMessage { platform: platform.into(), ..msg(user, Role::Everyone, text) };
    r.now = 200_000;
    assert_eq!(says(&r.send(on("twitch", "ana", "!slow"))).len(), 1);
    assert!(says(&r.send(on("youtube", "cy", "!slow"))).is_empty(), "shared across platforms");
    assert_eq!(says(&r.send(on("twitch", "ana", "!each"))).len(), 1);
    assert_eq!(says(&r.send(on("youtube", "cy", "!each"))).len(), 1, "YouTube has its own cooldown");
    assert!(says(&r.send(on("youtube", "dee", "!each"))).is_empty(), "but it still applies on YouTube");
    assert!(commands::list(r.db.conn()).unwrap().iter().any(|c| c.name == "each" && c.cooldown_per_platform), "saved");

    let list = says(&r.send(msg("ana", Role::Everyone, "!commands")));
    assert_eq!(list, ["Commands: !discord !each !hug !other !slow"], "only commands everyone can use");
    assert_eq!(commands::list(r.db.conn()).unwrap().iter().find(|c| c.name == "discord").unwrap().uses, 2);
}

#[test]
fn long_replies_are_clipped_to_one_line() {
    let mut r = Rig::new();
    commands::create(r.db.conn(), &cmd("long", "{args}")).unwrap();
    r.reload();
    let out = says(&r.send(msg("a", Role::Everyone, &format!("!long {}", "word ".repeat(200)))));
    assert_eq!(out[0].chars().count(), MAX_MESSAGE_CHARS);
    assert!(out[0].ends_with('…'));
}

#[test]
fn moderation_filters_and_permit() {
    let mut r = Rig::new();
    let m = ModerationConfig {
        terms: FilterRule { enabled: true, action: ModAction::Timeout { seconds: 600 }, exempt: Role::Moderator },
        blocked_terms: vec!["scam".into()],
        links: FilterRule { enabled: true, action: ModAction::Warn, exempt: Role::Subscriber },
        caps: FilterRule { enabled: true, action: ModAction::Delete, exempt: Role::Vip },
        ..Default::default()
    };
    m.validate().unwrap();
    store::set(r.db.conn(), "moderation", &m).unwrap();
    commands::create(r.db.conn(), &cmd("hi", "hello")).unwrap();
    r.reload();

    let out = r.send(msg("spam", Role::Everyone, "free SCAM here"));
    assert!(matches!(&out[..], [BotAction::Timeout { seconds: 600, login, .. }] if login == "spam"));
    let out = r.send(msg("ana", Role::Everyone, "see evil.com/x"));
    assert!(matches!(&out[0], BotAction::Delete { reason, .. } if reason == "links"));
    assert_eq!(says(&out), ["ANA, please don't post links."]);
    assert!(r.send(msg("ana", Role::Everyone, "clip: https://clips.twitch.tv/abc")).is_empty(), "allowed domain");
    assert!(r.send(msg("sub", Role::Subscriber, "my site example.org")).is_empty(), "subscribers exempt from links");
    assert!(matches!(&r.send(msg("ana", Role::Everyone, "WHY IS EVERYONE SHOUTING HERE"))[..], [BotAction::Delete { reason, .. }] if reason == "so many capitals"));
    assert!(says(&r.send(msg("ana", Role::Everyone, "!HI"))).len() == 1, "a short command is not shouting");

    // A filtered message runs no command.
    assert!(says(&r.send(msg("ana", Role::Everyone, "!hi evil.com"))).iter().all(|s| s != "hello"));

    assert_eq!(says(&r.send(msg("mod", Role::Moderator, "!permit @Ana"))), ["ana may post one link in the next 60 seconds."]);
    r.now = 30_000;
    assert!(r.send(msg("ana", Role::Everyone, "here: evil.com")).is_empty(), "permitted");
    r.now = 95_000;
    assert!(!r.send(msg("ana", Role::Everyone, "again evil.com")).is_empty(), "permit expired");
    assert!(says(&r.send(msg("ana", Role::Everyone, "!permit bo"))).is_empty(), "only moderators permit");

    let bad = ModerationConfig { caps_max_percent: 0, ..Default::default() };
    assert_eq!(bad.validate().unwrap_err().code(), "validation");
}

#[test]
fn timers_need_time_and_chat_and_respect_live() {
    let mut r = Rig::new();
    timers::create(r.db.conn(), &TimerInput { name: "Socials".into(), message: "Follow on {channel}!".into(), interval_minutes: 10, min_lines: 3, only_when_live: true, enabled: true }).unwrap();
    assert_eq!(timers::create(r.db.conn(), &TimerInput { name: "x".into(), message: "x".into(), interval_minutes: 0, min_lines: 0, only_when_live: true, enabled: true }).unwrap_err().code(), "validation");
    r.reload();
    r.now = 11 * 60_000;
    assert!(says(&r.tick()).is_empty(), "no chat yet");
    for i in 0..3 {
        r.send(msg(&format!("v{i}"), Role::Everyone, "hello"));
    }
    r.live = false;
    assert!(says(&r.tick()).is_empty(), "offline");
    r.live = true;
    assert_eq!(says(&r.tick()), ["Follow on rogue!"]);
    for i in 0..5 {
        r.send(msg(&format!("v{i}"), Role::Everyone, "more"));
    }
    r.now += 5 * 60_000;
    assert!(says(&r.tick()).is_empty(), "interval not reached");
    r.now += 5 * 60_000;
    assert_eq!(says(&r.tick()).len(), 1);
}

#[test]
fn loyalty_awards_active_chatters_and_commands() {
    let mut r = Rig::new();
    let l = LoyaltyConfig { enabled: true, points_name: "gems".into(), command: "gems".into(), points_per_interval: 10, interval_minutes: 5, active_minutes: 10, only_when_live: true };
    l.validate().unwrap();
    store::set(r.db.conn(), "loyalty", &l).unwrap();
    r.reload();
    r.send(msg("ana", Role::Everyone, "hi"));
    r.now = 2 * 60_000;
    r.send(msg("bo", Role::Everyone, "hey"));
    r.now = 5 * 60_000;
    let notes = r.tick();
    assert!(matches!(&notes[..], [BotAction::Note { text }] if text.contains("2 active chatters")));
    r.now = 11 * 60_000;
    r.tick(); // ana silent for 11 min: only bo earns
    assert_eq!(loyalty::points(r.db.conn(), "twitch", "u-ana").unwrap(), 10);
    assert_eq!(loyalty::points(r.db.conn(), "twitch", "u-bo").unwrap(), 20);
    r.live = false;
    r.now = 30 * 60_000;
    assert!(r.tick().is_empty(), "nothing offline");
    assert_eq!(says(&r.send(msg("ana", Role::Everyone, "!gems"))), ["ANA has 10 gems."]);
    assert_eq!(says(&r.send(msg("ana", Role::Everyone, "!gems @bo"))), ["bo has 20 gems."]);
    assert_eq!(says(&r.send(msg("ana", Role::Everyone, "!gems nobody"))), ["nobody has no gems yet."]);
    assert!(says(&r.send(msg("ana", Role::Everyone, "!addpoints ana 1000"))).is_empty(), "viewers cannot add points");
    assert_eq!(says(&r.send(msg("mod", Role::Moderator, "!addpoints @ana 90"))), ["ana now has 100 gems."]);
    assert_eq!(says(&r.send(msg("mod", Role::Moderator, "!removepoints bo 500"))), ["bo now has 0 gems."], "never below zero");
    let top = loyalty::leaderboard(r.db.conn(), None, 10).unwrap();
    assert_eq!(top[0].login, "ana");
    assert_eq!(loyalty::leaderboard(r.db.conn(), Some("b"), 10).unwrap().len(), 1);
}

#[test]
fn giveaways_entry_rules_costs_and_fair_draws() {
    let mut r = Rig::new();
    let c = r.db.conn();
    loyalty::adjust(c, "twitch", "u-rich", "rich", "RICH", 100).unwrap();
    loyalty::adjust(c, "twitch", "u-poor", "poor", "POOR", 5).unwrap();
    let g = giveaways::start(c, &GiveawayInput { title: "Game key".into(), keyword: "!Join".into(), entry_cost: 10, min_role: Role::Everyone }).unwrap();
    assert_eq!(giveaways::start(c, &GiveawayInput { title: "Two".into(), keyword: "x".into(), entry_cost: 0, min_role: Role::Everyone }).unwrap_err().code(), "conflict");
    for u in ["rich", "rich", "poor"] {
        r.send(msg(u, Role::Everyone, "!join"));
    }
    r.send(msg("rich2", Role::Everyone, "!join please"));
    let c = r.db.conn();
    let g1 = giveaways::get(c, &g.id).unwrap();
    assert_eq!(g1.entries.len(), 1, "duplicates and unaffordable entries refused");
    assert_eq!(loyalty::points(c, "twitch", "u-rich").unwrap(), 90, "charged once");
    loyalty::adjust(c, "twitch", "u-poor", "poor", "POOR", 10).unwrap();
    r.send(msg("poor", Role::Everyone, "!JOIN"));
    let c = r.db.conn();
    giveaways::close(c, &g.id).unwrap();
    r.send(msg("late", Role::Everyone, "!join"));
    let c = r.db.conn();
    assert_eq!(giveaways::get(c, &g.id).unwrap().entries.len(), 2, "closed giveaways take no entries");
    let order: Vec<String> = giveaways::get(c, &g.id).unwrap().entries.iter().map(|e| e.login.clone()).collect();
    let (_, w1) = giveaways::draw(c, &g.id, &mut Seq(vec![1])).unwrap();
    assert_eq!((w1.login.as_str(), w1.winner_rank), (order[1].as_str(), Some(1)), "the random index picks that entrant");
    let (_, w2) = giveaways::draw(c, &g.id, &mut Seq(vec![5])).unwrap();
    assert_eq!((w2.login.as_str(), w2.winner_rank), (order[0].as_str(), Some(2)), "a winner is not drawn twice");
    assert_eq!(giveaways::draw(c, &g.id, &mut Seq(vec![])).unwrap_err().code(), "validation");

    let sub = giveaways::start(c, &GiveawayInput { title: "Subs".into(), keyword: "subs".into(), entry_cost: 0, min_role: Role::Subscriber }).unwrap();
    r.send(msg("viewer", Role::Everyone, "!subs"));
    r.send(msg("sub", Role::Subscriber, "!subs"));
    assert_eq!(giveaways::get(r.db.conn(), &sub.id).unwrap().entries.len(), 1);
}

#[test]
fn os_random_is_in_range_and_spread() {
    let mut r = OsRandom;
    let mut seen = [0u32; 6];
    for _ in 0..6000 {
        seen[r.below(6) as usize] += 1;
    }
    assert!(seen.iter().all(|&n| (800..1200).contains(&n)), "{seen:?}");
}
