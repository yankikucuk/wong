# 0015: Containers

Date: 2026-11-13
Status: accepted (project decision 38)

Separate cookie jars, as Zen has them (Firefox's container tabs). The owner
asked for containers "like Zen's"; in Zen's source a workspace carries a
`containerTabId` and its tabs open in that container, so wong does the same.

- **A container is a data store.** Each has a UUID that is the identifier
  of its own `WKWebsiteDataStore` (`dataStoreForIdentifier:`): its own
  cookies, local storage, caches and service workers. Logging in to a site
  in one container leaves it logged out in the others (`containers.rs`,
  tested; `container_ui.rs`).
- **Four to start with,** like Firefox: Personal, Work, Banking, Shopping,
  with colours and fixed store identifiers. Settings > Containers (once
  Privacy) lists them and adds or deletes them.
- **Assigned to workspaces.** Window > Edit Workspace (and New Workspace)
  picks a container or none (the shared default store, as before). New
  tabs of that workspace, previews (Glance) and pages it opens use the
  container's store. The sidebar heading shows the container with a dot in
  its colour. Tabs already open when the assignment changes keep their
  store: a web view cannot change store.
- **Moving a tab** to a workspace with another container moves its address
  and opens it there; the page reloads in the other cookie jar.
- **Deleting** a container sends its workspaces back to the shared cookies
  and queues its store; WebKit only removes a store no web view uses, so
  queued stores are removed at the next launch before any tab opens.
- **Clearing data** (Remove All Website Data, Clear History with site data)
  covers the shared store and every container's.
- **Private windows** keep their own non-persistent store and ignore
  containers.

Later: each container, and the shared store, can have a proxy of its own
(decision 60, [ADR 0037](0037-container-proxies.md)), and the separation of
logins was checked with two containers logged in to one site at once.

Not done: choosing a container per tab (Firefox can, Zen ties it to the
workspace), and moving a tab between containers without reloading
(impossible in WebKit).
