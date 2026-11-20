//! Bookmarks and bookmark folders, stored as a tree.
//!
//! Every node has a parent (`None` for the top level) and a position among
//! its siblings. Positions are kept dense (0, 1, 2, ...) after every change
//! so ordering is simply `ORDER BY position`.

use std::collections::HashMap;
use std::rc::Rc;

use rusqlite::{OptionalExtension, params};

use super::{Library, LibraryResult, now};

/// A bookmark's or folder's row id in the library database.
pub type NodeId = i64;

/// Whether a node holds other nodes or an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    /// Holds other nodes, never an address.
    Folder,
    /// Holds an address, never other nodes.
    Bookmark,
}

impl NodeKind {
    /// The kind stored as `kind` in the `bookmarks` table.
    fn stored(self) -> &'static str {
        match self {
            NodeKind::Folder => "folder",
            NodeKind::Bookmark => "bookmark",
        }
    }

    /// The kind for a stored `kind` value; the table's CHECK allows only
    /// the two values of [`Self::stored`].
    fn from_stored(kind: &str) -> NodeKind {
        if kind == "folder" {
            NodeKind::Folder
        } else {
            NodeKind::Bookmark
        }
    }
}

/// A bookmark or folder with its children (folders only).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookmarkNode {
    /// The node's row in the library database.
    pub id: NodeId,
    /// Folder or bookmark.
    pub kind: NodeKind,
    /// The name the user gave it (or the page title when it was added).
    pub title: String,
    /// Set for bookmarks, `None` for folders.
    pub url: Option<String>,
    /// In display order; always empty for bookmarks.
    pub children: Vec<BookmarkNode>,
}

impl Library {
    /// Adds a bookmark at the end of `parent` (top level when `None`).
    pub fn add_bookmark(
        &self,
        parent: Option<NodeId>,
        title: &str,
        url: &str,
    ) -> LibraryResult<NodeId> {
        self.insert_node(parent, NodeKind::Bookmark, title, Some(url))
    }

    /// Adds an empty folder at the end of `parent`.
    pub fn add_folder(&self, parent: Option<NodeId>, title: &str) -> LibraryResult<NodeId> {
        self.insert_node(parent, NodeKind::Folder, title, None)
    }

    /// Gives a bookmark or folder a new name.
    pub fn rename_node(&self, id: NodeId, title: &str) -> LibraryResult<()> {
        self.connection
            .execute(
                "UPDATE bookmarks SET title = ?2 WHERE id = ?1",
                params![id, title],
            )
            .map_err(|error| error.to_string())?;
        self.bookmarks_changed();
        Ok(())
    }

    /// Deletes a bookmark, or a folder with everything inside it. The
    /// delete and the renumbering of its siblings are one transaction:
    /// stopped halfway, they left a gap in the positions (ADR 0035, F21).
    pub fn delete_node(&self, id: NodeId) -> LibraryResult<()> {
        let result = self.in_transaction(|| {
            let parent = self.parent_of(id)?;
            self.connection
                .execute("DELETE FROM bookmarks WHERE id = ?1", params![id])
                .map_err(|error| error.to_string())?;
            self.renumber(parent)
        });
        self.bookmarks_changed();
        result
    }

    /// Moves a node into `new_parent` at `position` (clamped to the end).
    /// Moving a folder into itself or one of its descendants is refused.
    /// All of the move's statements are one transaction: stopped halfway,
    /// they left two siblings on one position (ADR 0035, F21).
    pub fn move_node(
        &self,
        id: NodeId,
        new_parent: Option<NodeId>,
        position: usize,
    ) -> LibraryResult<()> {
        let result = self.in_transaction(|| self.move_node_steps(id, new_parent, position));
        self.bookmarks_changed();
        result
    }

    /// The statements of [`Self::move_node`], run inside its transaction:
    /// the checks, the new parent, and the positions in both folders.
    fn move_node_steps(
        &self,
        id: NodeId,
        new_parent: Option<NodeId>,
        position: usize,
    ) -> LibraryResult<()> {
        if let Some(target) = new_parent {
            if target == id || self.is_descendant(target, id)? {
                return Err("a folder cannot be moved into itself".to_string());
            }
            if self.kind_of(target)? != Some(NodeKind::Folder) {
                return Err("bookmarks can only be moved into folders".to_string());
            }
        }
        let old_parent = self.parent_of(id)?;

        let mut siblings = self.child_ids(new_parent)?;
        siblings.retain(|sibling| *sibling != id);
        siblings.insert(position.min(siblings.len()), id);
        self.connection
            .execute(
                "UPDATE bookmarks SET parent_id = ?2 WHERE id = ?1",
                params![id, new_parent],
            )
            .map_err(|error| error.to_string())?;
        for (index, sibling) in siblings.iter().enumerate() {
            self.connection
                .execute(
                    "UPDATE bookmarks SET position = ?2 WHERE id = ?1",
                    params![sibling, index as i64],
                )
                .map_err(|error| error.to_string())?;
        }
        if old_parent != new_parent {
            self.renumber(old_parent)?;
        }
        Ok(())
    }

    /// The whole tree, top level first, in display order.
    pub fn bookmark_tree(&self) -> LibraryResult<Vec<BookmarkNode>> {
        Ok(self.cached_bookmark_tree()?.as_ref().clone())
    }

    /// The tree without copying it, from memory when no bookmark changed
    /// since it was last read. The sidebar, the menus, the icon cache
    /// and the suggestions all ask for it, many times between two
    /// changes (ADR 0035, F10).
    pub(super) fn cached_bookmark_tree(&self) -> LibraryResult<Rc<Vec<BookmarkNode>>> {
        if let Some(tree) = self.bookmark_tree.borrow().as_ref() {
            return Ok(tree.clone());
        }
        let tree = Rc::new(self.read_bookmark_tree()?);
        self.bookmark_tree.replace(Some(tree.clone()));
        Ok(tree)
    }

    /// The address of every bookmark, in every folder. These are the
    /// bookmark addresses on disk (the site icon cache may keep icons for
    /// their sites, `model::site_icon_cache`).
    pub fn bookmark_addresses(&self) -> LibraryResult<Vec<String>> {
        fn walk(nodes: &[BookmarkNode], output: &mut Vec<String>) {
            for node in nodes {
                output.extend(node.url.clone());
                walk(&node.children, output);
            }
        }
        let mut output = Vec::new();
        walk(&self.cached_bookmark_tree()?, &mut output);
        Ok(output)
    }

    /// Every folder as (id, depth, title), depth-first, for folder pickers.
    pub fn folders(&self) -> LibraryResult<Vec<(NodeId, usize, String)>> {
        fn walk(nodes: &[BookmarkNode], depth: usize, output: &mut Vec<(NodeId, usize, String)>) {
            for node in nodes.iter().filter(|node| node.kind == NodeKind::Folder) {
                output.push((node.id, depth, node.title.clone()));
                walk(&node.children, depth + 1, output);
            }
        }
        let mut output = Vec::new();
        walk(&self.cached_bookmark_tree()?, 0, &mut output);
        Ok(output)
    }

    /// Adds imported bookmarks into a new folder named `folder_title` at
    /// the end of the top level, in one transaction. Returns how many
    /// bookmarks were added.
    pub fn import_into_new_folder(
        &self,
        folder_title: &str,
        nodes: &[super::bookmarks_html::ImportedNode],
    ) -> LibraryResult<usize> {
        let result = self.in_transaction(|| {
            let folder = self.add_folder(None, folder_title)?;
            self.import_nodes(folder, nodes)
        });
        // Also after a rollback: what was read meanwhile is not there.
        self.bookmarks_changed();
        result
    }

    /// Adds `nodes` and their contents under `parent`, in file order;
    /// returns how many bookmarks were added.
    fn import_nodes(
        &self,
        parent: NodeId,
        nodes: &[super::bookmarks_html::ImportedNode],
    ) -> LibraryResult<usize> {
        let mut added = 0;
        for node in nodes {
            match &node.url {
                Some(url) => {
                    self.add_bookmark(Some(parent), &node.title, url)?;
                    added += 1;
                }
                None => {
                    let folder = self.add_folder(Some(parent), &node.title)?;
                    added += self.import_nodes(folder, &node.children)?;
                }
            }
        }
        Ok(added)
    }

    // MARK: Helpers

    /// Adds a node at the end of `parent`; refused when `parent` is not a
    /// folder.
    fn insert_node(
        &self,
        parent: Option<NodeId>,
        kind: NodeKind,
        title: &str,
        url: Option<&str>,
    ) -> LibraryResult<NodeId> {
        if let Some(parent) = parent
            && self.kind_of(parent)? != Some(NodeKind::Folder)
        {
            return Err("bookmarks can only be added to folders".to_string());
        }
        // The next position comes from the index on (parent, position).
        // Counting the siblings read all of them for every insert, which
        // made importing a large folder quadratic (ADR 0035, F21).
        self.connection
            .prepare_cached(
                "INSERT INTO bookmarks (parent_id, kind, title, url, position, created_at)
                 VALUES (?1, ?2, ?3, ?4,
                     (SELECT COALESCE(MAX(position) + 1, 0) FROM bookmarks WHERE parent_id IS ?1),
                     ?5)",
            )
            .and_then(|mut statement| {
                statement.execute(params![parent, kind.stored(), title, url, now()])
            })
            .map_err(|error| error.to_string())?;
        self.bookmarks_changed();
        Ok(self.connection.last_insert_rowid())
    }

    /// Reads every bookmark and folder with one query and puts the tree
    /// together in memory. One query per folder, as before, meant 151
    /// statements for a library with 150 folders.
    fn read_bookmark_tree(&self) -> LibraryResult<Vec<BookmarkNode>> {
        let mut statement = self
            .connection
            .prepare_cached(
                "SELECT id, parent_id, kind, title, url FROM bookmarks ORDER BY parent_id, position",
            )
            .map_err(|error| error.to_string())?;
        let mut children_by_parent: HashMap<Option<NodeId>, Vec<BookmarkNode>> = HashMap::new();
        let rows = statement
            .query_map([], |row| {
                let parent: Option<NodeId> = row.get(1)?;
                let kind: String = row.get(2)?;
                let node = BookmarkNode {
                    id: row.get(0)?,
                    kind: NodeKind::from_stored(&kind),
                    title: row.get(3)?,
                    url: row.get(4)?,
                    children: Vec::new(),
                };
                Ok((parent, node))
            })
            .map_err(|error| error.to_string())?;
        for row in rows {
            let (parent, node) = row.map_err(|error| error.to_string())?;
            children_by_parent.entry(parent).or_default().push(node);
        }
        Ok(assemble_tree(None, &mut children_by_parent))
    }

    /// The children of `parent` (top level for `None`), in position order.
    fn child_ids(&self, parent: Option<NodeId>) -> LibraryResult<Vec<NodeId>> {
        let mut statement = self
            .connection
            .prepare("SELECT id FROM bookmarks WHERE parent_id IS ?1 ORDER BY position")
            .map_err(|error| error.to_string())?;
        let ids = statement
            .query_map(params![parent], |row| row.get(0))
            .map_err(|error| error.to_string())?
            .collect::<Result<_, _>>()
            .map_err(|error| error.to_string())?;
        Ok(ids)
    }

    /// The folder holding `id`; `None` at the top level. An unknown id is
    /// an error.
    fn parent_of(&self, id: NodeId) -> LibraryResult<Option<NodeId>> {
        self.connection
            .query_row(
                "SELECT parent_id FROM bookmarks WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .map_err(|error| error.to_string())
    }

    /// The kind of `id`; `None` for an unknown id.
    fn kind_of(&self, id: NodeId) -> LibraryResult<Option<NodeKind>> {
        let kind: Option<String> = self
            .connection
            .query_row(
                "SELECT kind FROM bookmarks WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| error.to_string())?;
        Ok(kind.as_deref().map(NodeKind::from_stored))
    }

    /// Whether `candidate` lies somewhere inside `ancestor`.
    fn is_descendant(&self, candidate: NodeId, ancestor: NodeId) -> LibraryResult<bool> {
        let mut current = self.parent_of(candidate)?;
        while let Some(parent) = current {
            if parent == ancestor {
                return Ok(true);
            }
            current = self.parent_of(parent)?;
        }
        Ok(false)
    }

    /// Makes the positions in `parent` dense again (0, 1, 2, …) after a
    /// node left it.
    fn renumber(&self, parent: Option<NodeId>) -> LibraryResult<()> {
        for (index, id) in self.child_ids(parent)?.into_iter().enumerate() {
            self.connection
                .execute(
                    "UPDATE bookmarks SET position = ?2 WHERE id = ?1",
                    params![id, index as i64],
                )
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }
}

/// The children of `parent` in order, each folder with its own children,
/// taken out of `children_by_parent` (rows grouped by parent, in
/// position order).
fn assemble_tree(
    parent: Option<NodeId>,
    children_by_parent: &mut HashMap<Option<NodeId>, Vec<BookmarkNode>>,
) -> Vec<BookmarkNode> {
    let mut children = children_by_parent.remove(&parent).unwrap_or_default();
    for child in &mut children {
        if child.kind == NodeKind::Folder {
            child.children = assemble_tree(Some(child.id), children_by_parent);
        }
    }
    children
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tree_is_read_whole_and_follows_every_change() {
        let library = Library::open_in_memory();
        let news = library.add_folder(None, "News").unwrap();
        let deep = library.add_folder(Some(news), "Deep").unwrap();
        library
            .add_bookmark(Some(deep), "BBC", "https://bbc.com/")
            .unwrap();
        let rust = library
            .add_bookmark(None, "Rust", "https://rust-lang.org/")
            .unwrap();
        // Read once, then changed in each way a bookmark can change: the
        // tree kept in memory must never be the old one.
        assert_eq!(titles(&library.bookmark_tree().unwrap()), ["News", "Rust"]);
        assert_eq!(
            library.bookmark_tree().unwrap()[0].children[0].children[0].title,
            "BBC"
        );
        library.rename_node(rust, "Rust home").unwrap();
        assert_eq!(
            titles(&library.bookmark_tree().unwrap()),
            ["News", "Rust home"]
        );
        library.move_node(rust, Some(news), 0).unwrap();
        assert_eq!(
            titles(&library.bookmark_tree().unwrap()[0].children),
            ["Rust home", "Deep"]
        );
        assert_eq!(
            library.bookmark_addresses().unwrap(),
            ["https://rust-lang.org/", "https://bbc.com/"]
        );
        library.delete_node(deep).unwrap();
        assert_eq!(
            library.bookmark_addresses().unwrap(),
            ["https://rust-lang.org/"]
        );
        assert_eq!(library.folders().unwrap(), [(news, 0, "News".to_string())]);
    }

    #[test]
    fn a_refused_move_changes_nothing() {
        let library = Library::open_in_memory();
        let outer = library.add_folder(None, "Outer").unwrap();
        let inner = library.add_folder(Some(outer), "Inner").unwrap();
        library.add_bookmark(None, "A", "https://a.com/").unwrap();
        let before = library.bookmark_tree().unwrap();
        assert!(library.move_node(outer, Some(inner), 0).is_err());
        assert_eq!(library.bookmark_tree().unwrap(), before);
        // The connection is not left inside a transaction.
        assert!(library.add_bookmark(None, "B", "https://b.com/").is_ok());
        assert_eq!(library.bookmark_tree().unwrap().len(), 3);
    }

    #[test]
    fn imported_bookmarks_keep_their_order() {
        use super::super::bookmarks_html::ImportedNode;
        let library = Library::open_in_memory();
        let nodes: Vec<ImportedNode> = (0..40)
            .map(|number| ImportedNode {
                title: format!("Site {number}"),
                url: Some(format!("https://site{number}.example/")),
                children: Vec::new(),
            })
            .collect();
        assert_eq!(
            library.import_into_new_folder("Imported", &nodes).unwrap(),
            40
        );
        let tree = library.bookmark_tree().unwrap();
        let imported: Vec<&str> = titles(&tree[0].children);
        let expected: Vec<String> = (0..40).map(|number| format!("Site {number}")).collect();
        assert_eq!(imported, expected);
    }

    fn titles(nodes: &[BookmarkNode]) -> Vec<&str> {
        nodes.iter().map(|node| node.title.as_str()).collect()
    }

    #[test]
    fn bookmarks_and_folders_form_a_tree() {
        let library = Library::open_in_memory();
        let news = library.add_folder(None, "News").unwrap();
        library
            .add_bookmark(None, "Rust", "https://rust-lang.org/")
            .unwrap();
        library
            .add_bookmark(Some(news), "BBC", "https://bbc.com/")
            .unwrap();

        let tree = library.bookmark_tree().unwrap();
        assert_eq!(titles(&tree), ["News", "Rust"]);
        assert_eq!(titles(&tree[0].children), ["BBC"]);
        assert_eq!(tree[1].url.as_deref(), Some("https://rust-lang.org/"));
        // Every bookmark's address, also inside folders.
        assert_eq!(
            library.bookmark_addresses().unwrap(),
            ["https://bbc.com/", "https://rust-lang.org/"]
        );
    }

    #[test]
    fn deleting_a_folder_deletes_its_contents_and_closes_the_gap() {
        let library = Library::open_in_memory();
        let folder = library.add_folder(None, "Folder").unwrap();
        library
            .add_bookmark(Some(folder), "Inside", "https://a.com/")
            .unwrap();
        library
            .add_bookmark(None, "After", "https://b.com/")
            .unwrap();
        library.delete_node(folder).unwrap();

        let tree = library.bookmark_tree().unwrap();
        assert_eq!(titles(&tree), ["After"]);
        let remaining: i64 = library
            .connection
            .query_row("SELECT COUNT(*) FROM bookmarks", [], |row| row.get(0))
            .unwrap();
        assert_eq!(remaining, 1);
        library
            .add_bookmark(None, "Last", "https://c.com/")
            .unwrap();
        assert_eq!(titles(&library.bookmark_tree().unwrap()), ["After", "Last"]);
    }

    #[test]
    fn moving_reorders_and_reparents() {
        let library = Library::open_in_memory();
        let a = library.add_bookmark(None, "A", "https://a.com/").unwrap();
        library.add_bookmark(None, "B", "https://b.com/").unwrap();
        let folder = library.add_folder(None, "F").unwrap();

        library.move_node(folder, None, 0).unwrap();
        assert_eq!(titles(&library.bookmark_tree().unwrap()), ["F", "A", "B"]);

        library.move_node(a, Some(folder), 0).unwrap();
        let tree = library.bookmark_tree().unwrap();
        assert_eq!(titles(&tree), ["F", "B"]);
        assert_eq!(titles(&tree[0].children), ["A"]);
    }

    #[test]
    fn folders_cannot_move_into_themselves() {
        let library = Library::open_in_memory();
        let outer = library.add_folder(None, "Outer").unwrap();
        let inner = library.add_folder(Some(outer), "Inner").unwrap();
        assert!(library.move_node(outer, Some(inner), 0).is_err());
        assert!(library.move_node(outer, Some(outer), 0).is_err());
    }

    #[test]
    fn bookmarks_only_go_into_folders() {
        let library = Library::open_in_memory();
        let bookmark = library.add_bookmark(None, "A", "https://a.com/").unwrap();
        assert!(
            library
                .add_bookmark(Some(bookmark), "B", "https://b.com/")
                .is_err()
        );
    }

    #[test]
    fn folder_list_is_depth_first() {
        let library = Library::open_in_memory();
        let work = library.add_folder(None, "Work").unwrap();
        library.add_folder(Some(work), "Docs").unwrap();
        library.add_folder(None, "Fun").unwrap();
        let folders: Vec<(usize, String)> = library
            .folders()
            .unwrap()
            .into_iter()
            .map(|(_, depth, title)| (depth, title))
            .collect();
        assert_eq!(
            folders,
            [(0, "Work".into()), (1, "Docs".into()), (0, "Fun".into())]
        );
    }

    #[test]
    fn imports_go_into_their_own_folder() {
        let library = Library::open_in_memory();
        library
            .add_bookmark(None, "Existing", "https://a.com/")
            .unwrap();
        let nodes = super::super::bookmarks_html::parse(
            "<DL><p><DT><H3>Work</H3><DL><p><DT><A HREF=\"https://b.com/\">B</A></DL><p><DT><A HREF=\"https://c.com/\">C</A></DL>",
        );
        let added = library.import_into_new_folder("Imported", &nodes).unwrap();
        assert_eq!(added, 2);
        let tree = library.bookmark_tree().unwrap();
        assert_eq!(titles(&tree), ["Existing", "Imported"]);
        assert_eq!(titles(&tree[1].children), ["Work", "C"]);
        assert_eq!(titles(&tree[1].children[0].children), ["B"]);
    }

    #[test]
    fn rename_changes_the_title() {
        let library = Library::open_in_memory();
        let id = library.add_bookmark(None, "Old", "https://a.com/").unwrap();
        library.rename_node(id, "New").unwrap();
        assert_eq!(library.bookmark_tree().unwrap()[0].title, "New");
    }
}
