//! Bookmarks and bookmark folders, stored as a tree.
//!
//! Every node has a parent (`None` for the top level) and a position among
//! its siblings. Positions are kept dense (0, 1, 2, ...) after every change
//! so ordering is simply `ORDER BY position`.

use rusqlite::{OptionalExtension, params};

use super::{Library, LibraryResult, now};

pub type NodeId = i64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Folder,
    Bookmark,
}

/// A bookmark or folder with its children (folders only).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookmarkNode {
    pub id: NodeId,
    pub kind: NodeKind,
    pub title: String,
    /// Set for bookmarks, `None` for folders.
    pub url: Option<String>,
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

    pub fn rename_node(&self, id: NodeId, title: &str) -> LibraryResult<()> {
        self.connection
            .execute(
                "UPDATE bookmarks SET title = ?2 WHERE id = ?1",
                params![id, title],
            )
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    /// Deletes a bookmark, or a folder with everything inside it.
    pub fn delete_node(&self, id: NodeId) -> LibraryResult<()> {
        let parent = self.parent_of(id)?;
        self.connection
            .execute("DELETE FROM bookmarks WHERE id = ?1", params![id])
            .map_err(|error| error.to_string())?;
        self.renumber(parent)
    }

    /// Moves a node into `new_parent` at `position` (clamped to the end).
    /// Moving a folder into itself or one of its descendants is refused.
    pub fn move_node(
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
        self.children_of(None)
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
        walk(&self.bookmark_tree()?, &mut output);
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
        walk(&self.bookmark_tree()?, 0, &mut output);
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
        self.connection
            .execute_batch("BEGIN")
            .map_err(|error| error.to_string())?;
        let result = self
            .add_folder(None, folder_title)
            .and_then(|folder| self.import_nodes(folder, nodes));
        let finish = if result.is_ok() { "COMMIT" } else { "ROLLBACK" };
        self.connection
            .execute_batch(finish)
            .map_err(|error| error.to_string())?;
        result
    }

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
        let position = self.child_ids(parent)?.len() as i64;
        let kind = match kind {
            NodeKind::Folder => "folder",
            NodeKind::Bookmark => "bookmark",
        };
        self.connection
            .execute(
                "INSERT INTO bookmarks (parent_id, kind, title, url, position, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![parent, kind, title, url, position, now()],
            )
            .map_err(|error| error.to_string())?;
        Ok(self.connection.last_insert_rowid())
    }

    fn children_of(&self, parent: Option<NodeId>) -> LibraryResult<Vec<BookmarkNode>> {
        let mut statement = self
            .connection
            .prepare("SELECT id, kind, title, url FROM bookmarks WHERE parent_id IS ?1 ORDER BY position")
            .map_err(|error| error.to_string())?;
        let rows: Vec<(NodeId, String, String, Option<String>)> = statement
            .query_map(params![parent], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .map_err(|error| error.to_string())?
            .collect::<Result<_, _>>()
            .map_err(|error| error.to_string())?;

        rows.into_iter()
            .map(|(id, kind, title, url)| {
                let kind = if kind == "folder" {
                    NodeKind::Folder
                } else {
                    NodeKind::Bookmark
                };
                let children = match kind {
                    NodeKind::Folder => self.children_of(Some(id))?,
                    NodeKind::Bookmark => Vec::new(),
                };
                Ok(BookmarkNode {
                    id,
                    kind,
                    title,
                    url,
                    children,
                })
            })
            .collect()
    }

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

    fn parent_of(&self, id: NodeId) -> LibraryResult<Option<NodeId>> {
        self.connection
            .query_row(
                "SELECT parent_id FROM bookmarks WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .map_err(|error| error.to_string())
    }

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
        Ok(kind.map(|kind| {
            if kind == "folder" {
                NodeKind::Folder
            } else {
                NodeKind::Bookmark
            }
        }))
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

#[cfg(test)]
mod tests {
    use super::*;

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
