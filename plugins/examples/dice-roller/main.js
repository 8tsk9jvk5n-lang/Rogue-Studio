// Dice roller: !roll, !roll d20, !roll 3d6.

function roll(count, sides) {
  const dice = [];
  for (let i = 0; i < count; i++) dice.push(1 + Math.floor(Math.random() * sides));
  return dice;
}

function describe(user, count, sides, dice) {
  const total = dice.reduce((a, b) => a + b, 0);
  const detail = dice.length > 1 ? ` (${dice.join(" + ")})` : "";
  return `🎲 ${user} rolled ${count}d${sides}: ${total}${detail}`;
}

rogue.on("chat", (m) => {
  const command = `!${String(rogue.settings.get("command") || "roll").toLowerCase()}`;
  const [first, arg = "d6"] = m.text.trim().split(/\s+/);
  if (first.toLowerCase() !== command) return;
  const match = /^(\d*)d(\d+)$/i.exec(arg);
  if (!match) {
    rogue.chat.send(`@${m.user} try ${command} d20 or ${command} 3d6`, { platform: m.platform });
    return;
  }
  const count = Math.max(1, Number(match[1] || 1));
  const sides = Number(match[2]);
  const most = Number(rogue.settings.get("maxDice")) || 10;
  if (count > most || sides < 2 || sides > 1000) {
    rogue.chat.send(`@${m.user} up to ${most} dice with 2–1000 sides`, { platform: m.platform });
    return;
  }
  const dice = roll(count, sides);
  rogue.chat.send(describe(m.user, count, sides, dice), { platform: m.platform });
  if (count === 1 && sides === 20 && dice[0] === 20) rogue.emit("natural20", { user: m.user });
});

rogue.action("roll", ({ count, sides }, { event }) => {
  const dice = roll(count, sides);
  const text = describe(event.user || "The streamer", count, sides, dice);
  rogue.chat.send(text);
  return text;
});
