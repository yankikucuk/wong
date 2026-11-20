# 0017: Live folders

Date: 2026-11-13
Status: accepted (project decision 39)

Sidebar folders whose entries come from the web, as Zen has them: a news
feed, or a GitHub repository's open issues or pull requests. The owner
picked live folders among Zen's features; when choosing, it was agreed
that wong may only contact the addresses the user adds, without cookies,
and must show them plainly in Settings. Live folders are the first
feature where wong makes network requests of its own.

- **Sources.** A feed address (RSS 2.0, RSS 1.0 or Atom) or a GitHub
  repository. GitHub is read through its public REST API
  (`/repos/{owner}/{repo}/issues`, which also lists pull requests) without
  signing in. Zen's GitHub folders use the user's GitHub login; wong
  deliberately does not, so private repositories and "assigned to me"
  lists are out of reach. That keeps the rule of no cookies, no tokens.
  Superseded in part by ADR 0020 (decision 42): the owner asked for an
  optional GitHub sign-in so private repositories show too.
- **Requests.** One ephemeral `NSURLSession` (`live_folder_fetch.rs`) with
  no cookie store, no cache and no credential store, so nothing from the
  user's browsing is sent and nothing is written to disk. Only `https`
  addresses are accepted, and a response is read only when it is still
  `https` after redirects, has a 2xx status and is at most 2 MB. The
  User-Agent is just "wong" (GitHub's API refuses requests without one).
  Callbacks arrive on the main queue.
- **When.** At launch (the first time a window shows the folder), every 30
  minutes from the app's one-minute timer, and on the folder's Refresh.
  Entries (at most 25) live in memory only.
- **Parsing.** `live_folders.rs` is pure and tested: `roxmltree` for feeds
  (a small, dependency-free XML reader that refuses DTDs, so entity tricks
  do not apply), `serde_json` for GitHub. Entries without an http(s) link
  are skipped; GitHub entries must point to github.com.
- **Shown.** A workspace's live folders sit at the top of its sidebar tab
  list. Entries are links, not tabs: clicking one opens it in a new tab,
  which keeps the sidebar light and means a live folder never holds web
  views. The blocks hold no tabs, so they count for nothing in the tab
  list's drag math (ADR 0016). Live folders are stored in the settings
  with the workspace they belong to; deleting the workspace deletes them.
- **Settings.** Settings > Privacy > Live folders lists each folder with
  the exact address wong requests and a Remove button.

## Later changes (2026-11-20)

- The ephemeral, cookie-less session is shared by all of wong's own
  requests since ADR 0033 (`services/own_requests.rs`);
  `live_folder_fetch.rs` goes through it. Redirects are followed only to
  https on the same host and port.
