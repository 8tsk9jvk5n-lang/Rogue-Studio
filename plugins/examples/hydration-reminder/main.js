// Hydration reminder: a reminder every N minutes while live.

let timer = null;
let count = 0;

function remind() {
  count += 1;
  if (rogue.settings.get("toChat")) rogue.chat.send(String(rogue.settings.get("message")));
  rogue.emit("reminder", { count });
  return `Reminder ${count} sent`;
}

function schedule() {
  if (timer !== null) clearInterval(timer);
  const minutes = Number(rogue.settings.get("minutes")) || 30;
  timer = setInterval(remind, minutes * 60 * 1000);
  rogue.log(`Reminding every ${minutes} minutes while live.`);
}

rogue.on("streamStarted", () => {
  count = 0;
  schedule();
});

rogue.on("streamStopped", () => {
  if (timer !== null) clearInterval(timer);
  timer = null;
  rogue.log(`Stream ended after ${count} reminder(s).`);
});

rogue.on("settingsChanged", () => {
  if (timer !== null) schedule();
});

rogue.action("remindNow", () => remind());
