// Chat poll: one poll at a time, one vote per viewer (per platform).

let poll = null; // { question, options, votes: Map(voter -> index), endsAt, timer }

function results() {
  if (!poll) return { active: false };
  const counts = poll.options.map(() => 0);
  for (const i of poll.votes.values()) counts[i] += 1;
  return { active: true, question: poll.question, options: poll.options, counts, total: poll.votes.size, endsAt: poll.endsAt };
}

function publish() {
  rogue.widgets.send("poll", results());
}

function end() {
  if (!poll) return "No poll is running";
  clearTimeout(poll.timer);
  const r = results();
  const best = Math.max(...r.counts);
  const winners = r.options.filter((_, i) => r.counts[i] === best && best > 0);
  const winner = winners.length === 1 ? winners[0] : winners.length ? `a tie: ${winners.join(", ")}` : "no votes";
  rogue.widgets.send("poll", { ...r, active: false, winner });
  if (rogue.settings.get("announce")) rogue.chat.send(`📊 Poll closed: "${r.question}" → ${winner} (${r.total} vote${r.total === 1 ? "" : "s"})`);
  rogue.emit("pollEnded", { question: r.question, winner, votes: r.total });
  rogue.storage.set("last", { question: r.question, winner, votes: r.total, at: Date.now() });
  poll = null;
  return `Ended: ${winner}`;
}

rogue.action("start", ({ question, options, seconds }) => {
  const choices = String(options).split("|").map((s) => s.trim()).filter(Boolean).slice(0, 6);
  if (choices.length < 2) throw new Error("A poll needs at least two choices, separated by |.");
  if (poll) end();
  poll = { question: String(question), options: choices, votes: new Map(), endsAt: Date.now() + seconds * 1000 };
  poll.timer = setTimeout(end, seconds * 1000);
  publish();
  if (rogue.settings.get("announce")) {
    const list = choices.map((c, i) => `${i + 1}) ${c}`).join("  ");
    rogue.chat.send(`📊 ${poll.question}  ${list}  — vote with !vote 1–${choices.length}`);
  }
  return `Poll started with ${choices.length} choices`;
});

rogue.action("end", () => end());

rogue.on("chat", (m) => {
  if (!poll) return;
  const match = /^!vote\s+(\S+)/i.exec(m.text.trim());
  if (!match) return;
  const n = Number(match[1]);
  const byName = poll.options.findIndex((o) => o.toLowerCase() === match[1].toLowerCase());
  const index = Number.isInteger(n) && n >= 1 && n <= poll.options.length ? n - 1 : byName;
  if (index < 0) return;
  poll.votes.set(`${m.platform}:${m.user.toLowerCase()}`, index);
  publish();
});

// The widget shows the last state when it (re)loads.
publish();
