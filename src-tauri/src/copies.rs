//! Copies of kept originals handed to other programs: the one *Open original*
//! opens and the one *Save a copy* saves.
//!
//! Windows marks a downloaded file as from the internet in an alternate data
//! stream beside its bytes, and Office opens a marked document in Protected
//! View. Synapse keeps only a source's bytes, so it can't tell which originals
//! had the mark: every copy gets it. Other systems have no such stream, and
//! their copies are written as they are.
//!
//! The copies *Open original* opens go to one folder in the system's temporary
//! folder, which is emptied when Synapse starts and closes ([`remove_opened`]).

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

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

/// A copy written this recently may be one another program is still starting
/// up to read, so it's left for the next time.
const JUST_OPENED: Duration = Duration::from_secs(60);

/// The folder the copies *Open original* opens go to, and nothing else.
pub fn opened_folder() -> PathBuf {
    std::env::temp_dir().join("synapse-originals")
}

/// Removes the copies *Open original* opened, except those just written and
/// those still in use. What can't be removed is left for the next time, never
/// an error: Synapse starts and closes all the same.
pub fn remove_opened() {
    empty(&opened_folder(), JUST_OPENED);
}

/// Removes everything in `folder` but files written less than `just_opened`
/// ago and files in use, and leaves `folder` itself. A link in it is removed,
/// never followed. If `folder` is itself a link, nothing is touched.
fn empty(folder: &Path, just_opened: Duration) {
    let removed = hold(folder).and_then(|_held| {
        for entry in std::fs::read_dir(folder)? {
            log_kept(remove(&entry?.path(), just_opened));
        }
        Ok(())
    });
    log_kept(removed);
}

fn log_kept(removed: io::Result<()>) {
    match removed {
        // Never there, or another Synapse removed it first.
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => eprintln!("[synapse] a copy opened earlier couldn't be removed: {err}"),
        Ok(()) => {}
    }
}

fn remove(path: &Path, just_opened: Duration) -> io::Result<()> {
    // Says what `path` itself is: a link, or a Windows junction, is not a
    // folder here, whatever it leads to.
    let metadata = std::fs::symlink_metadata(path)?;
    if metadata.is_dir() {
        empty(path, just_opened);
        return match std::fs::remove_dir(path) {
            // Something in it was left.
            Err(err) if err.kind() == io::ErrorKind::DirectoryNotEmpty => Ok(()),
            removed => removed,
        };
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTypeExt;
        // Windows removes a link to a folder as a folder. Only the link goes.
        if metadata.file_type().is_symlink_dir() {
            return std::fs::remove_dir(path);
        }
    }
    // A time in the future is a clock that was changed since.
    let age = metadata.modified()?.elapsed();
    if age.unwrap_or_else(|ahead| ahead.duration()) < just_opened {
        return Ok(());
    }
    #[cfg(windows)]
    check_unused(path)?;
    std::fs::remove_file(path)
}

/// Refuses a file any program has open. Deleting it isn't enough to find out:
/// that works on a file opened by a program that allows it. Other systems
/// can't tell, but there a program keeps the file it has open.
#[cfg(windows)]
fn check_unused(path: &Path) -> io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    std::fs::OpenOptions::new()
        .read(true)
        // Shared with nobody, so it fails if anyone has it.
        .share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map(drop)
}

/// Checks that `folder` is a real folder, not a link, and keeps it from being
/// replaced with one for as long as the result lives.
#[cfg(windows)]
fn hold(folder: &Path) -> io::Result<std::fs::File> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    const FILE_SHARE_READ_WRITE: u32 = 0x3;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    // Opened as itself, and not shared for deleting, which moving needs too.
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(folder)?;
    let attributes = held.metadata()?.file_attributes();
    if attributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)
        != FILE_ATTRIBUTE_DIRECTORY
    {
        return Err(io::Error::other("its folder is a link or not a folder"));
    }
    Ok(held)
}

/// Checks that `folder` is a real folder, not a link, and this user's own. The
/// temporary folder may be shared, but only a folder's owner (or someone they
/// let write in it) can replace what's in it with a link.
#[cfg(unix)]
fn hold(folder: &Path) -> io::Result<std::fs::Metadata> {
    use std::os::unix::fs::MetadataExt;
    unsafe extern "C" {
        safe fn geteuid() -> u32;
    }
    let metadata = std::fs::symlink_metadata(folder)?;
    if !metadata.is_dir() || metadata.uid() != geteuid() {
        return Err(io::Error::other(
            "its folder is a link, not a folder, or another user's",
        ));
    }
    Ok(metadata)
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

    /// Writes a file as if `age` ago, with the folders it needs.
    fn write_aged(path: &Path, age: Duration) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"copy").unwrap();
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - age)
            .unwrap();
    }

    const HOUR: Duration = Duration::from_secs(60 * 60);

    /// Links `link` to the folder `target`: a junction on Windows, which any
    /// user can make, unlike a symbolic link there.
    fn link_folder(target: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
        #[cfg(windows)]
        assert!(std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([link, target])
            .status()
            .unwrap()
            .success());
        assert!(link.join("kept").exists(), "the link leads nowhere");
    }

    #[test]
    fn the_folder_is_synapses_own_in_the_temporary_folder() {
        let folder = opened_folder();
        assert_eq!(folder.parent(), Some(std::env::temp_dir().as_path()));
        assert_eq!(folder.file_name().unwrap(), "synapse-originals");
    }

    #[test]
    fn emptying_removes_everything_inside_and_nothing_beside() {
        let dir = scratch("copies-empty");
        let folder = dir.join("originals");
        write_aged(&folder.join("0a").join("Lecture 3.docx"), HOUR);
        write_aged(&folder.join("0b").join("deep").join("er").join("a"), HOUR);
        write_aged(&folder.join("loose"), HOUR);
        write_aged(&dir.join("originals-2").join("kept"), HOUR);
        write_aged(&dir.join("kept"), HOUR);

        empty(&folder, JUST_OPENED);

        assert!(names(&folder).is_empty());
        assert!(dir.join("originals-2").join("kept").exists());
        assert!(dir.join("kept").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_missing_folder_is_left_missing() {
        let dir = scratch("copies-empty-missing");
        empty(&dir.join("originals"), JUST_OPENED);
        assert!(names(&dir).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_copy_just_opened_is_left_and_older_ones_go() {
        let dir = scratch("copies-empty-recent");
        write_aged(&dir.join("0a").join("new"), Duration::ZERO);
        write_aged(&dir.join("0a").join("old"), HOUR);
        write_aged(&dir.join("0b").join("old"), HOUR);
        // Written before the clock was put back.
        write_aged(&dir.join("0c").join("ahead"), Duration::ZERO);
        std::fs::File::options()
            .write(true)
            .open(dir.join("0c").join("ahead"))
            .unwrap()
            .set_modified(std::time::SystemTime::now() + HOUR)
            .unwrap();

        empty(&dir, JUST_OPENED);

        assert_eq!(names(&dir), ["0a"]);
        assert_eq!(names(&dir.join("0a")), ["new"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_link_inside_is_removed_and_what_it_leads_to_kept() {
        let dir = scratch("copies-empty-link");
        let folder = dir.join("originals");
        let outside = dir.join("outside");
        write_aged(&outside.join("kept"), HOUR);
        std::fs::create_dir_all(folder.join("0a")).unwrap();
        link_folder(&outside, &folder.join("link"));
        link_folder(&outside, &folder.join("0a").join("link"));
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.join("kept"), folder.join("0a").join("file")).unwrap();

        empty(&folder, Duration::ZERO);

        assert!(names(&folder).is_empty());
        assert_eq!(names(&outside), ["kept"]);
        assert_eq!(std::fs::read(outside.join("kept")).unwrap(), b"copy");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_folder_that_is_a_link_is_not_emptied() {
        let dir = scratch("copies-empty-linked");
        let outside = dir.join("outside");
        write_aged(&outside.join("kept"), HOUR);
        link_folder(&outside, &dir.join("originals"));

        empty(&dir.join("originals"), Duration::ZERO);

        assert!(dir.join("originals").join("kept").exists());
        assert!(hold(&dir.join("originals")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A folder its owner can't list stands in for one that can't be removed.
    /// (The superuser can list any, and then it's simply removed.)
    #[cfg(unix)]
    #[test]
    fn what_cannot_be_removed_does_not_stop_the_rest() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("copies-empty-refused");
        for name in ["0a", "0b", "0c"] {
            write_aged(&dir.join(name).join("a"), HOUR);
        }
        let locked = dir.join("0b");
        std::fs::set_permissions(&locked, PermissionsExt::from_mode(0o000)).unwrap();
        let superuser = std::fs::read_dir(&locked).is_ok();

        empty(&dir, JUST_OPENED);

        if superuser {
            assert!(names(&dir).is_empty());
        } else {
            assert_eq!(names(&dir), ["0b"]);
            std::fs::set_permissions(&locked, PermissionsExt::from_mode(0o700)).unwrap();
            assert_eq!(names(&locked), ["a"]);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Word doesn't let others delete a file it has open; other programs do.
    #[cfg(windows)]
    #[test]
    fn a_file_in_use_is_left_until_it_is_closed() {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 0x1;
        const FILE_SHARE_ALL: u32 = 0x7;
        let dir = scratch("copies-empty-in-use");
        for shared in [FILE_SHARE_READ, FILE_SHARE_ALL] {
            for name in ["0a", "0b", "0c"] {
                write_aged(&dir.join(name).join("a"), HOUR);
            }
            write_aged(&dir.join("0b").join("b"), HOUR);
            let open = std::fs::OpenOptions::new()
                .read(true)
                .share_mode(shared)
                .open(dir.join("0b").join("a"))
                .unwrap();

            empty(&dir, JUST_OPENED);
            assert_eq!(names(&dir), ["0b"]);
            assert_eq!(names(&dir.join("0b")), ["a"]);

            // Not deleted as it closes, either.
            drop(open);
            assert_eq!(names(&dir.join("0b")), ["a"]);
            empty(&dir, JUST_OPENED);
            assert!(names(&dir).is_empty());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_being_emptied_cannot_be_replaced() {
        let dir = scratch("copies-empty-held");
        std::fs::create_dir(dir.join("originals")).unwrap();
        let held = hold(&dir.join("originals")).unwrap();
        assert!(std::fs::rename(dir.join("originals"), dir.join("moved")).is_err());
        assert!(std::fs::remove_dir(dir.join("originals")).is_err());
        drop(held);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
