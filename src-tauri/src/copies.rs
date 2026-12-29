//! Copies of kept originals handed to other programs: the one *Open original*
//! opens and the one *Save a copy* saves.
//!
//! Windows marks a downloaded file as from the internet in an alternate data
//! stream beside its bytes, and Office opens a marked document in Protected
//! View. Synapse keeps only a source's bytes, so it can't tell which originals
//! had the mark: every copy gets it. Other systems have no such stream, and
//! their copies are written as they are.

use std::io;
use std::path::Path;
#[cfg(any(windows, test))]
use std::path::PathBuf;

/// What Windows keeps in the mark: zone 3 is the internet.
#[cfg(any(windows, test))]
const MARK: &str = "[ZoneTransfer]\r\nZoneId=3\r\n";

/// Where the mark of the file at `path` goes. The path is made absolute
/// first: `a:Zone.Identifier` would be a file on drive A, and a dot or space
/// Windows drops from the end of a name would be kept before the colon.
#[cfg(any(windows, test))]
fn mark_path(path: &Path) -> io::Result<PathBuf> {
    let mut marked = std::path::absolute(path)?.into_os_string();
    marked.push(":Zone.Identifier");
    Ok(marked.into())
}

/// Marks the file at `path` as from the internet, replacing any mark it has.
#[cfg(windows)]
fn mark(path: &Path) -> io::Result<()> {
    std::fs::write(mark_path(path)?, MARK)
}

#[cfg(not(windows))]
fn mark(_path: &Path) -> io::Result<()> {
    Ok(())
}

/// Why a copy to open wasn't written.
#[derive(Debug)]
pub enum OpenCopyError {
    /// The copy itself couldn't be written.
    Write(io::Error),
    /// The copy couldn't be marked, so it was removed again.
    Mark(io::Error),
}

/// Writes the copy *Open original* opens. It's marked before this returns: a
/// copy that can't be marked is an error, never opened without its mark.
pub fn write_to_open(path: &Path, bytes: &[u8]) -> Result<(), OpenCopyError> {
    write_to_open_with(path, bytes, mark)
}

fn write_to_open_with(
    path: &Path,
    bytes: &[u8],
    mark: impl Fn(&Path) -> io::Result<()>,
) -> Result<(), OpenCopyError> {
    std::fs::write(path, bytes).map_err(OpenCopyError::Write)?;
    mark(path).map_err(|err| {
        let _ = std::fs::remove_file(path);
        OpenCopyError::Mark(err)
    })
}

/// Writes the copy *Save a copy* saves. Many USB sticks and some network
/// folders can't hold the mark, so a copy that can't be marked is still saved.
pub fn write_saved(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_saved_with(path, bytes, mark)
}

fn write_saved_with(
    path: &Path,
    bytes: &[u8],
    mark: impl Fn(&Path) -> io::Result<()>,
) -> io::Result<()> {
    // Marked after the bytes, since replacing a file may drop its streams.
    std::fs::write(path, bytes)?;
    if let Err(err) = mark(path) {
        eprintln!("[synapse] a saved copy couldn't be marked as from the internet: {err}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh folder under the build's `target/`. Removed by the caller.
    fn scratch(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-dbs")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn names(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect()
    }

    /// What a volume without alternate streams answers.
    fn no_streams(_path: &Path) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::InvalidFilename))
    }

    #[test]
    fn the_mark_names_the_internet_zone() {
        assert_eq!(MARK, "[ZoneTransfer]\r\nZoneId=3\r\n");
    }

    #[test]
    fn a_one_letter_name_is_not_taken_for_a_drive() {
        let marked = mark_path(Path::new("a")).unwrap();
        assert!(marked.is_absolute());
        assert_eq!(marked.parent(), std::env::current_dir().ok().as_deref());
        assert!(marked.to_string_lossy().ends_with("a:Zone.Identifier"));
    }

    #[test]
    fn a_copy_to_open_is_whole_before_it_is_marked() {
        let dir = scratch("copies-open");
        let path = dir.join("Lecture 3.docx");
        write_to_open_with(&path, b"new", |marked| {
            assert_eq!(marked, path);
            assert_eq!(std::fs::read(marked).unwrap(), b"new");
            Ok(())
        })
        .unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_copy_to_open_that_cannot_be_marked_is_refused_and_removed() {
        let dir = scratch("copies-open-unmarked");
        let path = dir.join("Lecture 3.docx");
        let refused = write_to_open_with(&path, b"new", no_streams);
        assert!(matches!(refused, Err(OpenCopyError::Mark(_))));
        assert!(names(&dir).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_saved_copy_that_cannot_be_marked_is_kept() {
        let dir = scratch("copies-saved-unmarked");
        let path = dir.join("Lecture 3.docx");
        std::fs::write(&path, b"an older, longer file").unwrap();
        write_saved_with(&path, b"new", no_streams).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert_eq!(names(&dir), ["Lecture 3.docx"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_copy_that_cannot_be_written_is_an_error() {
        let dir = scratch("copies-unwritable");
        let path = dir.join("missing").join("Lecture 3.docx");
        assert!(write_saved(&path, b"new").is_err());
        let refused = write_to_open(&path, b"new");
        assert!(matches!(refused, Err(OpenCopyError::Write(_))));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Off Windows a copy is its bytes and nothing else.
    #[cfg(not(windows))]
    #[test]
    fn other_systems_write_only_the_copy() {
        let dir = scratch("copies-plain");
        write_to_open(&dir.join("a"), b"new").unwrap();
        write_saved(&dir.join("a"), b"newer").unwrap();
        assert_eq!(names(&dir), ["a"]);
        assert_eq!(std::fs::read(dir.join("a")).unwrap(), b"newer");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Reads the mark back as Windows would, from the file's own stream.
    #[cfg(windows)]
    fn read_mark(path: &Path) -> io::Result<String> {
        let mut stream = path.as_os_str().to_owned();
        stream.push(":Zone.Identifier");
        std::fs::read_to_string(stream)
    }

    #[cfg(windows)]
    #[test]
    fn both_copies_carry_the_mark_and_their_bytes() {
        let dir = scratch("copies-marked");
        let opened = dir.join("Lecture 3.docx");
        write_to_open(&opened, b"opened").unwrap();
        let saved = dir.join("Lecture 3 copy.docx");
        write_saved(&saved, b"saved").unwrap();

        assert_eq!(read_mark(&opened).unwrap(), MARK);
        assert_eq!(read_mark(&saved).unwrap(), MARK);
        assert_eq!(std::fs::read(&opened).unwrap(), b"opened");
        assert_eq!(std::fs::read(&saved).unwrap(), b"saved");
        assert_eq!(names(&dir).len(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A file already there may have no mark, or one that says it's trusted
    /// and is longer than ours.
    #[cfg(windows)]
    #[test]
    fn replacing_a_file_leaves_it_marked() {
        let dir = scratch("copies-replaced");
        let path = dir.join("Lecture 3.docx");
        type Write = fn(&Path, &[u8]);
        let writes: [Write; 2] = [
            |path, bytes| write_to_open(path, bytes).unwrap(),
            |path, bytes| write_saved(path, bytes).unwrap(),
        ];
        for write in writes {
            let _ = std::fs::remove_file(&path);
            std::fs::write(&path, b"an older, longer file").unwrap();
            write(&path, b"new");
            assert_eq!(read_mark(&path).unwrap(), MARK);

            let trusted = "[ZoneTransfer]\r\nZoneId=0\r\nHostUrl=http://example.com/file\r\n";
            std::fs::write(mark_path(&path).unwrap(), trusted).unwrap();
            write(&path, b"newer");
            assert_eq!(read_mark(&path).unwrap(), MARK);
            assert_eq!(std::fs::read(&path).unwrap(), b"newer");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Windows drops a dot at the end of a name; the mark has to follow.
    #[cfg(windows)]
    #[test]
    fn a_name_windows_shortens_is_marked_without_a_stray_file() {
        let dir = scratch("copies-dot");
        write_saved(&dir.join("Lecture 3."), b"saved").unwrap();
        assert_eq!(names(&dir), ["Lecture 3"]);
        assert_eq!(read_mark(&dir.join("Lecture 3")).unwrap(), MARK);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
