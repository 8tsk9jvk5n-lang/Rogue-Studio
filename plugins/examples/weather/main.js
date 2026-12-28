// Weather from Open-Meteo (https://open-meteo.com, free, no key).

const CODES = {
  0: "clear", 1: "mostly clear", 2: "partly cloudy", 3: "overcast", 45: "fog", 48: "fog",
  51: "light drizzle", 53: "drizzle", 55: "heavy drizzle", 61: "light rain", 63: "rain", 65: "heavy rain",
  71: "light snow", 73: "snow", 75: "heavy snow", 80: "showers", 81: "showers", 82: "heavy showers",
  95: "thunderstorm", 96: "thunderstorm with hail", 99: "thunderstorm with hail",
};
let lastAsk = 0;

async function weather(city) {
  const geo = await rogue.http.fetch(`https://geocoding-api.open-meteo.com/v1/search?count=1&name=${encodeURIComponent(city)}`);
  const place = (geo.json().results || [])[0];
  if (!place) throw new Error(`I couldn't find "${city}".`);
  const units = rogue.settings.get("units") === "fahrenheit" ? "fahrenheit" : "celsius";
  const res = await rogue.http.fetch(
    `https://api.open-meteo.com/v1/forecast?latitude=${place.latitude}&longitude=${place.longitude}&current=temperature_2m,weather_code&temperature_unit=${units}`,
  );
  const data = res.json();
  if (!res.ok || data.error) throw new Error(data.reason || `Open-Meteo answered ${res.status}.`);
  const c = data.current;
  return `${Math.round(c.temperature_2m)}°${units === "fahrenheit" ? "F" : "C"}, ${CODES[c.weather_code] || "unknown"} in ${place.name}`;
}

rogue.on("chat", async (m) => {
  const match = /^!weather(?:\s+(.+))?$/i.exec(m.text.trim());
  if (!match) return;
  if (Date.now() - lastAsk < 10000) return; // one answer every 10 s
  lastAsk = Date.now();
  try {
    rogue.chat.send(`🌤️ ${await weather(match[1] || rogue.settings.get("city"))}`, { platform: m.platform });
  } catch (e) {
    rogue.chat.send(`@${m.user} ${e.message}`, { platform: m.platform });
  }
});

rogue.action("update", async () => {
  const text = await weather(rogue.settings.get("city"));
  rogue.variables.set("weather", text);
  return text;
});
