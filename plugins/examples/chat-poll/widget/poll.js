// Shows the poll the plugin sends with rogue.widgets.send("poll", …).
const el = (id) => document.getElementById(id);
let hideTimer = null;
let tick = null;

function render(r) {
  clearTimeout(hideTimer);
  clearInterval(tick);
  if (!r || (!r.active && !r.winner)) {
    el("poll").classList.add("hidden");
    return;
  }
  el("poll").classList.remove("hidden");
  el("q").textContent = r.question;
  const max = Math.max(1, ...r.counts);
  el("bars").replaceChildren(
    ...r.options.map((o, i) => {
      const li = document.createElement("li");
      if (!r.active && r.counts[i] === max && r.counts[i] > 0) li.className = "win";
      li.innerHTML = `<div class="fill"></div><span class="label"></span><span class="count"></span>`;
      li.querySelector(".fill").style.width = `${r.total ? (r.counts[i] / r.total) * 100 : 0}%`;
      li.querySelector(".label").textContent = `${i + 1}. ${o}`;
      li.querySelector(".count").textContent = r.counts[i];
      return li;
    }),
  );
  const foot = () => {
    if (!r.active) return `Result: ${r.winner} · ${r.total} vote${r.total === 1 ? "" : "s"}`;
    const left = Math.max(0, Math.round((r.endsAt - Date.now()) / 1000));
    return `!vote 1–${r.options.length} · ${r.total} vote${r.total === 1 ? "" : "s"} · ${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")} left`;
  };
  el("foot").textContent = foot();
  if (r.active) tick = setInterval(() => (el("foot").textContent = foot()), 1000);
  else hideTimer = setTimeout(() => el("poll").classList.add("hidden"), 15000);
}

Rogue.onPlugin(render);
