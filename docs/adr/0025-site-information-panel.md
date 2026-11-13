# 0025: Site information panel

Date: 2026-11-13
Status: accepted (project decision 42)

Zen's site data panel, picked by the owner: one place for everything wong
keeps about the shown site.

- **Where.** A transient popover at the top right of the page, like the
  Boost editor, opened from View > Site Information… and from a new item
  at the end of the shield's menu. The shield menu keeps its quick
  per-site switch.
- **What.** The site (as protection, zoom and Boosts know it, without
  "www."), whether the page is HTTPS with only secure content, the
  per-site tracker and ad blocking switch (the existing
  `toggleProtectionForSite:`), remembered camera, microphone and location
  answers with Forget, the zoom level with Reset when it is not 100 %, Boost
  Site… and Show Hidden Elements (standard windows only), and Remove
  Cookies and Data….
- **Removing data.** After a confirmation, every kind of website data
  record whose registrable domain is the site's, or a parent of it
  (`record_matches`, tested), is removed from the tab's own data store, so
  a container workspace clears its own jar and leaves the shared one
  alone; then the page reloads. Checked with an httpbin.org test cookie:
  present before, gone after.
