# Stream Deck plugin

The Rogue Studio plugin for Elgato's Stream Deck app (7.1+, Windows and macOS).

- `src/`: the code. `link.js` connects and pairs, `press.js` decides what a
  key does, `draw.js` draws the keys, `plugin.js` ties them to Elgato's SDK.
- `app.roguestudio.desktop.sdPlugin/`: manifest, icons, the settings pages
  (`ui/`) and the bundled code (`bin/`, built).
- `release/`: the installable file that ships with Rogue Studio (built).
- `test/fake-deck.mjs`: a stand-in for the Stream Deck app, for tests.

```bash
npm run streamdeck                                  # bundle, validate and pack
npx vitest run src/__tests__/streamdeck             # run the built plugin
npx streamdeck link streamdeck/app.roguestudio.desktop.sdPlugin   # use it from this folder
```

Commit `bin/` and `release/` with your changes. The other side of the
connection is `src-tauri/src/streamdeck.rs`; when the messages change, raise
`PROTOCOL` in both.
