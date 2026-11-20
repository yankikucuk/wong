//! A small, strict CSV reader (RFC 4180) for password exports (ADR 0048,
//! "Import from Bitwarden").
//!
//! It knows what exports really contain: a byte order mark at the start,
//! fields in double quotes with `""` for a quote inside, commas and line
//! breaks inside quoted fields, and lines ending in CRLF or LF. It is
//! strict about the rest: a quote in the middle of an unquoted field or
//! after a closing quote, or a file that ends inside quotes, is an error
//! with its line number, because guessing at a broken export could turn
//! one password into two fields.

use crate::model::passwords::secret::wipe_string;

/// Why a file is not CSV wong can read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CsvError {
    /// The file ends inside a quoted field that started on this line.
    UnterminatedQuote { line: usize },
    /// A quote where none may be, on this line.
    StrayQuote { line: usize },
    /// More rows than an export of a person's logins can have.
    TooManyRows,
}

/// The most rows read: the import's entry limit and the header.
pub const ROW_LIMIT: usize = super::ENTRY_LIMIT + 1;

/// Where the reader is inside the current field.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    /// At the start of a field: a quote here opens a quoted field.
    FieldStart,
    /// Inside an unquoted field.
    Unquoted,
    /// Inside a quoted field.
    Quoted,
    /// Just after the quote that closed a quoted field: only a comma, a
    /// line break or the end may follow (or a second quote, for `""`).
    AfterQuote,
}

/// The rows of `text`, each a list of fields. Blank lines are skipped.
/// When the text is refused, every field read so far (passwords among
/// them) is wiped before the error is returned.
pub fn parse(text: &str) -> Result<Vec<Vec<String>>, CsvError> {
    let mut reader = Reader::new();
    reader.read_or_wipe(text)?;
    Ok(std::mem::take(&mut reader.rows))
}

/// Adds `character` to `field`. When the field must grow, its text is
/// copied into a larger buffer and the old buffer is wiped, so a growing
/// password leaves no freed copy behind (`String::push` would reallocate
/// without wiping).
fn push_wiping(field: &mut String, character: char) {
    let needed = field.len() + character.len_utf8();
    if needed > field.capacity() {
        let mut larger = String::with_capacity((field.capacity() * 2).max(needed).max(32));
        larger.push_str(field);
        wipe_string(field);
        *field = larger;
    }
    field.push(character);
}

/// Wipes every field of `row` and empties them.
fn wipe_row(row: &mut [String]) {
    for field in row {
        wipe_string(field);
    }
}

/// The reader's progress through a file.
struct Reader {
    rows: Vec<Vec<String>>,
    row: Vec<String>,
    field: String,
    state: State,
    /// Line breaks read so far (inside quotes too).
    line: usize,
    /// The line the open quoted field started on.
    quote_line: usize,
    /// Whether the row has a quoted field, so `""` alone is a row with
    /// one empty field rather than a blank line.
    row_has_quotes: bool,
}

impl Reader {
    /// A reader at the start of a file.
    fn new() -> Reader {
        Reader {
            rows: Vec::new(),
            row: Vec::new(),
            field: String::new(),
            state: State::FieldStart,
            line: 0,
            quote_line: 0,
            row_has_quotes: false,
        }
    }

    /// Reads all of `text` into the reader's rows. On an error, wipes
    /// what it read (see [`Reader::wipe`]) before returning it.
    fn read_or_wipe(&mut self, text: &str) -> Result<(), CsvError> {
        let result = self.read(text);
        if result.is_err() {
            self.wipe();
        }
        result
    }

    /// Reads all of `text`, stopping at the first error.
    fn read(&mut self, text: &str) -> Result<(), CsvError> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut characters = text.chars().peekable();
        while let Some(character) = characters.next() {
            if character == '\r' && self.state != State::Quoted {
                // CRLF (or a lone CR) ends the line.
                if characters.peek() == Some(&'\n') {
                    characters.next();
                }
                self.end_row()?;
                continue;
            }
            self.take(character)?;
        }
        self.finish()
    }

    /// Wipes and empties every field read so far: the finished rows, the
    /// row being read and the field being read.
    fn wipe(&mut self) {
        for row in &mut self.rows {
            wipe_row(row);
        }
        wipe_row(&mut self.row);
        wipe_string(&mut self.field);
    }

    /// The line being read, counted from 1 as editors do, for errors.
    fn line_number(&self) -> usize {
        self.line + 1
    }

    /// One character that is not the CR of a line ending outside quotes.
    fn take(&mut self, character: char) -> Result<(), CsvError> {
        match (self.state, character) {
            (State::Quoted, '"') => self.state = State::AfterQuote,
            (State::Quoted, '\n') => {
                self.line += 1;
                push_wiping(&mut self.field, '\n');
            }
            (State::Quoted, other) => push_wiping(&mut self.field, other),
            (State::AfterQuote, '"') => {
                push_wiping(&mut self.field, '"');
                self.state = State::Quoted;
            }
            (State::FieldStart, '"') => {
                self.quote_line = self.line_number();
                self.row_has_quotes = true;
                self.state = State::Quoted;
            }
            (_, ',') => self.end_field(),
            (_, '\n') => self.end_row()?,
            (State::AfterQuote, _) | (State::Unquoted, '"') => {
                return Err(CsvError::StrayQuote {
                    line: self.line_number(),
                });
            }
            (State::FieldStart | State::Unquoted, other) => {
                push_wiping(&mut self.field, other);
                self.state = State::Unquoted;
            }
        }
        Ok(())
    }

    /// Closes the current field and starts the next one in the row.
    fn end_field(&mut self) {
        self.row.push(std::mem::take(&mut self.field));
        self.state = State::FieldStart;
    }

    /// Closes the current row at a line break outside quotes. A blank
    /// line is dropped; a row past [`ROW_LIMIT`] stops the whole read.
    fn end_row(&mut self) -> Result<(), CsvError> {
        self.end_field();
        self.line += 1;
        let mut row = std::mem::take(&mut self.row);
        let blank = row.len() == 1 && row[0].is_empty() && !self.row_has_quotes;
        self.row_has_quotes = false;
        if !blank {
            if self.rows.len() >= ROW_LIMIT {
                // The row is no longer the reader's, so its wipe is here.
                wipe_row(&mut row);
                return Err(CsvError::TooManyRows);
            }
            self.rows.push(row);
        }
        Ok(())
    }

    /// Ends the text: an open quote is an error, and a last row without
    /// a line break after it still counts.
    fn finish(&mut self) -> Result<(), CsvError> {
        if self.state == State::Quoted {
            return Err(CsvError::UnterminatedQuote {
                line: self.quote_line,
            });
        }
        if !self.field.is_empty() || !self.row.is_empty() || self.state == State::AfterQuote {
            self.end_row()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(text: &str) -> Vec<Vec<String>> {
        parse(text).unwrap_or_else(|error| panic!("{error:?}"))
    }

    #[test]
    fn plain_rows_split_on_commas_and_lines() {
        assert_eq!(rows("a,b,c\n1,2,3\n"), [["a", "b", "c"], ["1", "2", "3"]]);
        assert_eq!(rows("a,b\r\n1,2"), [["a", "b"], ["1", "2"]]);
        assert_eq!(rows("a,,c\n"), [["a", "", "c"]]);
    }

    #[test]
    fn quoted_fields_keep_commas_quotes_and_line_breaks() {
        let parsed = rows(
            "name,password\r\n\"Bank, main\",\"fake \"\"quoted\"\" pass\"\n\"multi\r\nline\",x\n",
        );
        assert_eq!(parsed[1], ["Bank, main", "fake \"quoted\" pass"]);
        assert_eq!(parsed[2], ["multi\r\nline", "x"]);
    }

    #[test]
    fn a_byte_order_mark_is_dropped() {
        assert_eq!(
            rows("\u{feff}folder,name\n,x\n"),
            [["folder", "name"], ["", "x"]]
        );
    }

    #[test]
    fn blank_lines_are_skipped_but_empty_fields_kept() {
        assert_eq!(rows("a\n\n\nb\n"), [["a"], ["b"]]);
        assert_eq!(rows(",\n"), [["", ""]]);
        assert_eq!(rows("\"\"\n"), [[""]]);
    }

    #[test]
    fn broken_quoting_is_an_error_with_its_line() {
        assert_eq!(
            parse("a,b\n\"open,c\nd"),
            Err(CsvError::UnterminatedQuote { line: 2 })
        );
        assert_eq!(
            parse("a,b\nx\"y,z\n"),
            Err(CsvError::StrayQuote { line: 2 })
        );
        assert_eq!(
            parse("\"done\"x,1\n"),
            Err(CsvError::StrayQuote { line: 1 })
        );
    }

    /// Whether the reader holds no text: every field it kept is empty.
    fn holds_no_text(reader: &Reader) -> bool {
        reader.field.is_empty()
            && reader.row.iter().all(String::is_empty)
            && reader.rows.iter().flatten().all(String::is_empty)
    }

    #[test]
    fn a_refused_file_leaves_no_field_behind() {
        for text in [
            "name,password\nsite,fake-secret\n\"open,fake-other",
            "name,password\nsite,fake-secret\nx,fake-\"stray\n",
            "name,password\nsite,fake-secret\nnext,\"fake-other\"x\n",
        ] {
            let mut reader = Reader::new();
            assert!(reader.read_or_wipe(text).is_err(), "{text}");
            assert!(!reader.rows.is_empty(), "{text}");
            assert!(holds_no_text(&reader), "{text}");
        }
    }

    #[test]
    fn a_file_past_the_row_limit_leaves_no_field_behind() {
        let text = "fake-secret\n".repeat(ROW_LIMIT + 1);
        let mut reader = Reader::new();
        assert_eq!(reader.read_or_wipe(&text), Err(CsvError::TooManyRows));
        assert_eq!(reader.rows.len(), ROW_LIMIT);
        assert!(holds_no_text(&reader));
    }

    #[test]
    fn a_lone_carriage_return_ends_a_line() {
        assert_eq!(rows("a\rb"), [["a"], ["b"]]);
    }
}
