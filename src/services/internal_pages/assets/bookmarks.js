/**
 * wong://bookmarks: the bookmark tree with folders.
 *
 * - Click a bookmark to open it; click a folder to open or close it.
 * - Rename and delete from the buttons that appear on hover.
 * - Drag a row onto a folder to move it inside, or onto another row to
 *   place it before that row.
 */

"use strict";

const titleElement = document.getElementById("title");
const newFolderButton = document.getElementById("new-folder");
const content = document.getElementById("content");

/** Folder ids the user opened, kept while the tab lives. */
const openFolders = new Set(JSON.parse(sessionStorage.getItem("openFolders") || "[]"));

/** Strings of the active language, set by refresh(). */
let strings = {};

/** Id of the row being dragged. */
let draggedId = 0;

/** Reads the tree again and draws it, with the folders the user opened. */
async function refresh() {
  const data = await loadPageData();
  strings = data.strings;
  document.documentElement.lang = data.language;
  document.title = strings.title;
  titleElement.textContent = strings.title;
  newFolderButton.textContent = strings.newFolder;

  content.replaceChildren();
  if (data.tree.length === 0) {
    content.append(element("div", { className: "empty-state", textContent: strings.empty }));
    return;
  }
  const list = element("div", { className: "card" });
  appendNodes(list, data.tree, null, 0);
  content.append(list);
}

/**
 * Adds rows for `nodes` (and the contents of open folders) to `list`.
 * @param {HTMLElement} list
 * @param {any[]} nodes
 * @param {number | null} parentId
 * @param {number} depth
 */
function appendNodes(list, nodes, parentId, depth) {
  nodes.forEach((node, position) => {
    list.append(bookmarkRow(node, parentId, position, depth));
    if (node.kind === "folder" && openFolders.has(node.id)) {
      appendNodes(list, node.children, node.id, depth + 1);
    }
  });
}

/**
 * One bookmark or folder row, indented for its `depth`: a folder opens
 * and closes on click, a bookmark is a link to its address.
 * @param {any} node The bookmark or folder, as `api/data` sends it.
 * @param {number | null} parentId Its folder; null at the top level.
 * @param {number} position Its place among its folder's rows.
 * @param {number} depth How many folders it is inside.
 * @returns {HTMLElement}
 */
function bookmarkRow(node, parentId, position, depth) {
  const isFolder = node.kind === "folder";
  const label = node.title || (isFolder ? strings.untitledFolder : displayHost(node.url));
  const icon = isFolder
    ? element("span", { className: "badge folder-badge", textContent: openFolders.has(node.id) ? "▾" : "▸" })
    : rowMark(node.icon, label, node.plate);

  const row = element(
    isFolder ? "div" : "a",
    { className: "row", draggable: true, "data-id": node.id },
    icon,
    element(
      "div",
      { className: "row-text" },
      element("div", { className: "row-title", textContent: label }),
      isFolder ? "" : element("div", { className: "row-detail", textContent: displayHost(node.url) }),
    ),
    rowButton("✎", strings.rename, () => startRename(row, node)),
    rowButton("✕", strings.delete, () => remove(node), true),
  );
  // Each level of folders indents its rows by one step past the row inset.
  row.style.paddingLeft = `${12 + depth * 24}px`;
  if (isFolder) {
    row.onclick = () => toggleFolder(node.id);
  } else {
    row.href = node.url;
    row.title = node.url;
  }
  enableDragAndDrop(row, node, parentId, position);
  return row;
}

/**
 * A button that fades in on a row (rename, delete).
 * @param {string} symbol What the button shows.
 * @param {string} title Its name, for the tooltip and VoiceOver.
 * @param {() => void} action What a click does.
 * @param {boolean} [destructive] Whether it removes something; it then
 *   turns red under the pointer.
 * @returns {HTMLElement}
 */
function rowButton(symbol, title, action, destructive = false) {
  return element("button", {
    className: destructive ? "row-action destructive" : "row-action",
    textContent: symbol,
    title,
    "aria-label": title,
    onclick: (event) => {
      event.preventDefault();
      event.stopPropagation();
      action();
    },
  });
}

/**
 * Opens or closes a folder, remembered for this tab only.
 * @param {number} id The folder's id.
 */
function toggleFolder(id) {
  if (openFolders.has(id)) {
    openFolders.delete(id);
  } else {
    openFolders.add(id);
  }
  sessionStorage.setItem("openFolders", JSON.stringify([...openFolders]));
  refresh();
}

/**
 * Swaps the row title for a text field; Enter saves, Escape cancels,
 * and leaving the field saves too.
 * @param {HTMLElement} row The row being renamed.
 * @param {any} node Its bookmark or folder.
 */
function startRename(row, node) {
  const titleNode = row.querySelector(".row-title");
  const field = element("input", { className: "field", type: "text", value: node.title });
  field.style.width = "100%";
  const finish = async (save) => {
    field.onblur = null;
    if (save && field.value.trim() && field.value !== node.title) {
      await performAction({ op: "rename", id: node.id, title: field.value });
    }
    refresh();
  };
  field.onkeydown = (event) => {
    if (event.key === "Enter") finish(true);
    if (event.key === "Escape") finish(false);
  };
  field.onclick = (event) => event.preventDefault();
  field.onblur = () => finish(true);
  row.draggable = false;
  titleNode.replaceWith(field);
  field.focus();
  field.select();
}

/**
 * Deletes a bookmark, or a folder after asking when it holds anything.
 * @param {any} node The bookmark or folder.
 */
async function remove(node) {
  const needsConfirmation = node.kind === "folder" && node.children.length > 0;
  if (needsConfirmation && !confirm(strings.deleteFolderConfirm)) {
    return;
  }
  if (await performAction({ op: "delete", id: node.id })) {
    refresh();
  }
}

/**
 * Dropping on a folder moves inside it (at the end); dropping on any other
 * row moves to that row's position (see KNOWN-ISSUES: from above, within
 * the same folder, that lands after it).
 * @param {HTMLElement} row The row that is dragged and dropped on.
 * @param {any} node Its bookmark or folder.
 * @param {number | null} parentId Its folder; null at the top level.
 * @param {number} position Its place among its folder's rows.
 */
function enableDragAndDrop(row, node, parentId, position) {
  row.addEventListener("dragstart", (event) => {
    draggedId = node.id;
    event.dataTransfer.effectAllowed = "move";
  });
  row.addEventListener("dragover", (event) => {
    if (draggedId && draggedId !== node.id) {
      event.preventDefault();
      row.classList.add("drop-target");
    }
  });
  row.addEventListener("dragleave", () => {
    row.classList.remove("drop-target");
  });
  // The drag is over, dropped or given up. Without this a drag that was
  // given up left its bookmark "being dragged", and something else
  // dragged over a row later moved that bookmark.
  row.addEventListener("dragend", () => {
    draggedId = 0;
  });
  row.addEventListener("drop", async (event) => {
    event.preventDefault();
    row.classList.remove("drop-target");
    const target = node.kind === "folder"
      ? { parent: node.id, position: node.children.length }
      : { parent: parentId ?? 0, position };
    const moved = await performAction({ op: "move", id: draggedId, ...target });
    draggedId = 0;
    if (moved && node.kind === "folder") openFolders.add(node.id);
    refresh();
  });
}

newFolderButton.onclick = async () => {
  if (await performAction({ op: "add-folder", parent: 0, title: strings.untitledFolder })) {
    refresh();
  }
};

document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "visible") refresh();
});

refresh();
