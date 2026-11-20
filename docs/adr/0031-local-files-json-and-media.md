# 0031: Local files, the JSON viewer, images and media

Date: 2026-11-13
Status: accepted (project decision 48)

The decision 46 audit found that a file opened with wong became a search
that sent its path to the search engine, so local files were switched off.
The owner then asked for proper local file support, a JSON viewer that can
be turned off, and images (JPEG XL, HEIC and the usual ones) and audio and
video (Ogg, FLAC, M4A, MP4, MP3, AVI, MOV).

## Local files

- **Ways in:** Finder's Open With and the Dock (`application:openURLs:`),
  File > Open File… (⌘O, several files at once), launch arguments naming a
  file (made absolute first), and the address field: `file://` addresses
  and paths starting with `/` or `~/` (`address_input::resolve`). A local
  path is never turned into a search.
- **Loading:** WebKit shows a local file only through
  `loadFileURL:allowingReadAccessToURL:`. Every load in the window goes
  through `browser_window/local_files.rs` (`load_url`, `load_request`),
  which grants read access to the file's own folder, so an HTML file's
  pictures and style sheets load and nothing beyond that folder does.
  Scripts in a local page still cannot read other files: file access from
  file pages stays off.
- **Everywhere else:** the address field and tab show the file name;
  session restore and sleeping tabs reload local files with
  `load_url` (a restored history would not grant read access again); the
  new tab page's "recently visited" list keeps sites only.
- **Info.plist** offers wong in Open With for web pages, JSON, text, PDF,
  images and audio/video, ranked Alternate so wong never takes them over.

## JSON viewer

`browser_window/json_viewer.rs` installs `assets/json_viewer.js` at the
end of every main-frame document, in its own content world. When the
document's type is JSON it asks wong through a reply message whether the
viewer is on (Settings > Websites > JSON, on by default) and for its labels
in the interface language, so a change applies from the next page load
without touching open tabs. It then shows a tree (folding with native
`<details>`, colours for keys, strings, numbers and literals, light and
dark) with a Formatted/Raw switch. Data is only written with
`textContent`. Documents over 5 MB, or that do not parse, are left as they
are; above 2,000 values only the first two levels start open.

## Images and media, measured

Test files in every format were opened in wong on macOS 27, alone and
inside a local page:

- Images: PNG, JPEG, HEIC, HEICS, JPEG XL, AVIF, GIF, TIFF and BMP all
  show, as files and in `<img>`. WebKit decodes them; wong adds nothing.
- Audio and video: MP4, MOV, M4A, MP3, FLAC, WAV, Ogg (Opus) and WebM play.
- AVI and MKV do not: Matroska is refused outright (it used to become a
  download, copying the file into Downloads), and AVI opens a broken
  player. AVFoundation cannot play either (DivX/Xvid decoders and the
  Matroska container are not part of macOS).

For local files WebKit cannot show, and for the media types known not to
play (`local_files::is_unplayable_media`), the tab shows a "can't show
this file" page whose button opens the file in its default app. Nothing is
copied into Downloads.

## Not chosen

Playing AVI and MKV would mean bundling a decoder library such as FFmpeg
(tens of megabytes, LGPL obligations, a player of wong's own). That is
left to the owner as a separate decision.

## Later changes (2026-11-20)

- Only the top level of a JSON document starts open now
  (`assets/json_viewer.js`, `openDepth`), whatever its size; documents
  over 5 MB stay as raw text. A document that does not parse shows the
  parser's error above the raw text (ADR 0032, section 7). The viewer
  was restyled with the shared page sheet in ADR 0041.
