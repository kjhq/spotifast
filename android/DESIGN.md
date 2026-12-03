# Phone layout

Picked on 2 December 2026 from three mockups, each modelled on a real Android
app: Spotify, YouTube Music and Apple Music. The pick was **A, after Spotify for
Android**: the layout people already know, dense, with everything one tap away.
`src/ui/phone.rs` draws it. The pages under it are the desktop's.

## Look

- Spotifast's own dark palette (`theme::Palette::dark`) and Inter. Nothing
  here takes its colours from Spotify.
- Behind the mini player and at the top of Now Playing: the cover's colour,
  darkened until white text reads on it (linear luminance at most 0.045), with
  the hue kept. With no cover colour, the dark palette's surface.
- Now Playing always uses the dark palette, even in the light theme, since
  its controls are white. An accent colour the user picked is kept.
- Filter chips are pills, 32 tall. The chosen one is green on dark text, the
  others are surface grey.
- Page margins are 16 (the desktop uses 24).

## Screens

- **Tabs** along the bottom, 60 tall: Home, Search, Your Library. Each has an
  icon over its label, and the open tab is white while the others are grey.
- **Mini player** above the tabs: a 56-tall card with 8 around it. It holds the
  cover, the title, and either the artists or "Playing on <device>" in green.
  Then the devices, like and play buttons. A 2-point progress line runs along
  its bottom edge. Tapping the card opens Now Playing.
- **Home**: the avatar (the account menu), then the chips All / Music /
  Podcasts. Music hides the podcast shelf, which people have long asked
  Spotify for. Below that come two columns of 56-tall shortcut tiles with
  two-line names, then the shelves.
- **Search**: a "Search" heading and a field the width of the page.
- **Your Library**: the avatar and "Your Library", then the filters, the sort
  and the list. These are the desktop sidebar's.
- **Other pages**: a back arrow, then the page.
- **Now Playing**: full screen, top to bottom:
  - close, and "Playing from" with the source's name;
  - the cover, the full width;
  - the title and artists, with add-to-playlist and like as two separate
    buttons (another common request);
  - the seek bar with times;
  - shuffle, previous, a 66-point white play disc, next, repeat;
  - the device (green, it opens the devices list) and the queue;
  - a lyrics card that follows the song, with a Follow button after a
    scroll.

  Back closes it.

## Not built yet

These were in the mockups and come from what people ask Spotify for: a sleep
timer, a song radio button on Now Playing, and an A-Z bar on the library.
