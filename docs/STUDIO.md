# Studio

The preview is on top. Under it, as in OBS: **Scenes**, **Sources**, **Audio
mixer**, **Scene transitions** and **Controls**. Beside the preview are the
properties of the chosen source; **Hide properties** makes room for a bigger
picture.

## Sources

Everything in a scene is a source. The top of the list is drawn on top.

- **+** adds one. **Image** and **Video or sound** open the file window at
  once; you can choose more than one file.
- Or drag images, videos and sounds from your computer onto the window.
- Drag a source up or down to change the order. The arrows under the list do
  the same without a mouse.
- **Ctrl+Z** takes the last change back, **Ctrl+Shift+Z** does it again; the
  arrows at the top right do the same. **Delete** removes the chosen source.
- **Ctrl+C** and **Ctrl+V** copy a source, also to another scene; **Ctrl+D**
  makes a copy beside it. On a Mac, use ⌘.
- A picture that's smaller than your canvas keeps its own size when you add it.
- An orange triangle means the file is gone. Choose it again in the
  properties.
- Double-click a name (or press **F2**) to rename it.
- The eye hides a source, the lock keeps it from being moved or changed.
- The right mouse button, in the list or in the preview, has more: duplicate,
  fit to screen, original size, put in the middle, to the front, to the back.

A new scene opens at once. While you stream or record it doesn't: viewers
would see it empty.

## Chat, title and category

- **Show chat** at the top puts the chat of every connected platform next to
  the preview. Choosing a source shows its properties under the chat.
- **Title & category** under **Controls** changes them on Twitch, YouTube
  (title) and Kick, before or while you're live. See [PLATFORMS.md](PLATFORMS.md).

## Web pages

**+** under **Sources**, then **Web page**: paste the browser source link of
StreamElements, Streamlabs or another service. The page is see-through where
it's empty, and its sound has its own channel in the mixer.

- Windows only for now: on a Mac, OBS's part for this needs OBS's own
  interface around it.
- It draws pages with the same Chromium as OBS 30.2. Only add pages you trust.
- Pages can't read or steer Rogue Studio.
- The link often has a private code in it. It's in your backups and in a scene
  collection you export, and stays out of the log.

## Sound

- **+** under **Audio mixer** shows everything on your computer that can make
  sound: outputs, also the channels of Wave Link or Voicemeeter, microphones,
  and on Windows single programs. Click what you want; click again to take it out.
- These channels play in every scene, and aren't in your list of sources.
- Click the name of a channel for its name, device and filters.
- Want sound in one scene only? Add it with **+** under **Sources**.
- Sound that's in the mixer and in a scene plays once.
- Before you go live, Rogue Studio looks if there's sound and if your
  microphone hears anything. If not, it says so and you choose. A workflow or
  a Stream Deck key that goes live doesn't wait for this.
- A mix that has the other channels in it makes them sound twice. Add the mix,
  or the channels, not both.

## Folders

Choose a source and press **Put in a new folder**, then drag others onto the
folder. The eye and the lock of a folder work on everything in it. Removing a
folder keeps its sources. Folders are part of the scene: they're in
duplicates, exports and backups.

## Resolution

**Controls › Resolution & video**, or the size in the top bar.

- **Canvas**: what you build your scenes on. The list has your own screens
  and the usual sizes from 144p to 8K: widescreen, vertical, square,
  ultrawide, laptops and classic. Or type your own, up to 7680 on a side.
- **Output**: what viewers get. The list has what fits in the canvas and has
  its shape. The engine sends widths that divide by 4, so 854 × 480 goes out
  as 852 × 480.
- Changed while you stream or record? Then it's used once you stop both.

## Preview

Click a source to choose it, drag it to move it.

- **Corners** resize it in shape; hold **Shift** to stretch it. **Edges** stretch it.
- It lines up with the edges and the middle of the canvas; hold **Alt** to
  place it freely.
- Arrow keys move it by 1 pixel, with **Shift** by 10.
- Turned or mirrored sources can be moved here, and resized with the numbers
  in Pro mode.
- **Fit to canvas** in the properties makes it fill the canvas again.

You move what's live, too: viewers see it. Use Studio mode to prepare a scene
off air.
