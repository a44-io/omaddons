//! Where a client keeps BugGrabber's database (M3-D44): `!BugGrabber.lua` in each
//! account's `SavedVariables/`, and the file of every installed addon whose loaded TOC
//! lists `BugGrabberDB` under `## SavedVariables` (packs that embed BugGrabber, as bdUI,
//! Decursive and AdiBags do). Account-wide only: `BugGrabberDB` is an account-wide
//! global.
//!
//! The walk is bounded ([`ERRORS_MAX_ACCOUNTS`] account folders, [`ERRORS_MAX_FILES`]
//! files), and a bound hit is [`Coverage::Truncated`], never a clean result. A
//! `SavedVariables/` folder undo leaves alone (outside the client, or spelled two ways)
//! is skipped here too and counted. A folder on the way that is there and cannot be
//! listed is counted as well ([`Skipped::unlistable`]): the walk then did not cover the
//! client ([`Located::covered`]). Account folder names are personal data: accounts are
//! numbered as the privacy redactor numbers them (their names folded to lower case, in
//! order), and no type here prints or serializes a name.

use std::fmt;
use std::path::PathBuf;

use sha2::{Digest, Sha256};

use crate::engine::swap::{SvSkip, sv_skip};
use crate::fsx::FileStamp;
use crate::inventory::{FolderClass, Inventory};
use crate::limits::{ERRORS_MAX_ACCOUNTS, ERRORS_MAX_FILES};
use crate::privacy::WtfPathRedactor;
use crate::state::paths::ClientPaths;

/// The global BugGrabber keeps its database in.
pub const GLOBAL: &str = "BugGrabberDB";
/// BugGrabber's folder, whose SavedVariables file is `!BugGrabber.lua`.
pub const FOLDER: &str = "!BugGrabber";

/// One file that may hold a `BugGrabberDB`.
#[derive(Clone, PartialEq, Eq)]
pub struct DbFile {
    /// The account's ordinal (never the name): the `N` the privacy redactor writes as
    /// `account N` for its folder, in `-v` paths too.
    pub account: usize,
    /// `!BugGrabber`, or the folder of the addon that embeds the database.
    pub folder: String,
    /// Where it is: for reading only, never shown or serialized.
    pub path: PathBuf,
    pub stamp: FileStamp,
}

impl fmt::Debug for DbFile {
    /// Without the path, which names the account.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DbFile")
            .field("account", &self.account)
            .field("folder", &self.folder)
            .field("size", &self.stamp.size())
            .finish_non_exhaustive()
    }
}

/// Whether the client captures Lua errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capture {
    /// BugGrabber is installed, or left a database behind.
    BugGrabber,
    None,
}

/// `SavedVariables/` folders left alone, by why (as undo does), and the folders on the
/// way to them that could not be looked into.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Skipped {
    /// It resolves outside the client folder.
    pub symlinked: usize,
    /// A folder on its way is spelled two ways.
    pub two_spellings: usize,
    /// Folders of the walk that are there and could not be listed (the client's `WTF`,
    /// its `Account`, an account folder, a `SavedVariables/`): no permission, a link that
    /// leads nowhere, an I/O error. What such a folder holds is not known, so the walk
    /// did not cover the client ([`Located::covered`]), and it is never read as a client
    /// with no database (omad-lt1c6).
    pub unlistable: usize,
}

/// How much of the client the walk saw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coverage {
    Complete,
    /// A bound was hit: what was examined.
    Truncated {
        accounts: usize,
        files: usize,
    },
}

/// One `SavedVariables/` folder examined: a fingerprint of its file names, which changes
/// when a file comes or goes, not when one is rewritten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub account: usize,
    /// `sha256:` and the hex SHA-256 of the sorted file names, one per line.
    pub fingerprint: String,
}

/// What [`locate`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    pub files: Vec<DbFile>,
    pub capture: Capture,
    pub skipped: Skipped,
    pub coverage: Coverage,
    pub listings: Vec<Listing>,
    /// Account folders examined, with a `SavedVariables/` folder or not.
    pub accounts: usize,
}

impl Located {
    /// Whether the walk looked into every folder that may hold a database: no bound was
    /// hit and no folder on the way could not be listed. Only such a walk says that a
    /// database it did not find is gone.
    pub fn covered(&self) -> bool {
        self.coverage == Coverage::Complete && self.skipped.unlistable == 0
    }
}

/// An installed folder whose loaded TOC lists `BugGrabberDB` (or BugGrabber's own).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    pub folder: String,
}

/// The files of `client` that may hold BugGrabber's database. `inventory` must hold the
/// loaded TOCs (`Depth::Full`): an addon embeds the database when its TOC declares it.
pub fn locate(client: &ClientPaths, inventory: &Inventory) -> Located {
    let installed = inventory
        .folders
        .iter()
        .any(|f| f.name.eq_ignore_ascii_case(FOLDER));
    let declared: Vec<Declared> = inventory
        .folders
        .iter()
        .filter(|f| f.class != FolderClass::Invalid)
        .filter(|f| {
            f.toc.as_ref().is_some_and(|toc| {
                toc.saved_variables
                    .iter()
                    .any(|v| v.eq_ignore_ascii_case(GLOBAL))
            })
        })
        .map(|f| Declared {
            folder: f.name.clone(),
        })
        .collect();
    locate_in(client, installed, &declared)
}

/// [`locate`], from whether BugGrabber is installed and the folders that declare its
/// database.
pub fn locate_in(client: &ClientPaths, installed: bool, declared: &[Declared]) -> Located {
    // The file stems to look for: BugGrabber's own, then each embedding folder's.
    let mut stems: Vec<&str> = vec![FOLDER];
    for d in declared {
        if !stems.iter().any(|s| s.eq_ignore_ascii_case(&d.folder)) {
            stems.push(&d.folder);
        }
    }
    // Numbered as the redactor numbers them, so a database's `account N` and its `-v`
    // path always agree; in that order, so the accounts examined are the first ones.
    let names = WtfPathRedactor::for_client(client);
    let mut accounts: Vec<(usize, String, PathBuf)> = Vec::new();
    // Folders that are there and could not be listed, counted as the walk meets them.
    let mut unlistable = 0;
    for wtf in named(listed(client.client_dir(), &mut unlistable), "WTF") {
        for root in named(listed(&wtf, &mut unlistable), "Account") {
            for (name, dir) in dirs(listed(&root, &mut unlistable), &mut unlistable) {
                // Every name is learned below `REDACTOR_MAX_NAMES` account folders.
                let n = names.account(&name).unwrap_or(usize::MAX);
                accounts.push((n, name, dir));
            }
        }
    }
    accounts.sort();
    let examined = accounts.len().min(ERRORS_MAX_ACCOUNTS);
    let mut located = Located {
        files: Vec::new(),
        capture: Capture::None,
        skipped: Skipped::default(),
        coverage: Coverage::Complete,
        listings: Vec::new(),
        accounts: examined,
    };
    let mut files_cut = false;
    for (at, (n, _, account_dir)) in accounts.iter().take(examined).enumerate() {
        // An unlearned name sorts last, behind more than `ERRORS_MAX_ACCOUNTS` learned
        // ones, so it is never examined; its position stands in all the same.
        let account = if *n == usize::MAX { at + 1 } else { *n };
        for sv in named(listed(account_dir, &mut unlistable), "SavedVariables") {
            match sv_skip(client, &sv) {
                Some(SvSkip::Symlinked) => {
                    located.skipped.symlinked += 1;
                    continue;
                }
                Some(SvSkip::TwoSpellings) => {
                    located.skipped.two_spellings += 1;
                    continue;
                }
                None => {}
            }
            let Some(names) = file_names(&sv) else {
                unlistable += 1;
                continue;
            };
            located.listings.push(Listing {
                account,
                fingerprint: fingerprint(&names),
            });
            for name in &names {
                let Some(stem) = name
                    .len()
                    .checked_sub(4)
                    .filter(|&cut| name.is_char_boundary(cut))
                    .filter(|&cut| name[cut..].eq_ignore_ascii_case(".lua"))
                    .map(|cut| &name[..cut])
                else {
                    continue;
                };
                let Some(folder) = stems.iter().find(|s| s.eq_ignore_ascii_case(stem)) else {
                    continue;
                };
                if located.files.len() == ERRORS_MAX_FILES {
                    files_cut = true;
                    break;
                }
                let path = sv.join(name);
                if let Ok(Some(stamp)) = FileStamp::read(&path)
                    && stamp.is_file()
                {
                    located.files.push(DbFile {
                        account,
                        folder: (*folder).to_owned(),
                        path,
                        stamp,
                    });
                }
            }
        }
    }
    if examined < accounts.len() || files_cut {
        located.coverage = Coverage::Truncated {
            accounts: examined,
            files: located.files.len(),
        };
    }
    if installed || !located.files.is_empty() {
        located.capture = Capture::BugGrabber;
    }
    located.skipped.unlistable = unlistable;
    located
}

/// The entries of `dir`: none for a folder that is not there (or a name that is no
/// folder), and `None` for one that is there and cannot be listed, which is not known
/// to be empty.
fn entries(dir: &std::path::Path) -> Option<Vec<std::fs::DirEntry>> {
    use std::io::ErrorKind;
    match std::fs::read_dir(dir) {
        Ok(listing) => Some(listing.filter_map(Result::ok).collect()),
        Err(err) => {
            let absent = match err.kind() {
                ErrorKind::NotADirectory => true,
                // A link that leads nowhere is there: what it led to is not known.
                ErrorKind::NotFound => dir.symlink_metadata().is_err(),
                _ => false,
            };
            absent.then(Vec::new)
        }
    }
}

/// [`entries`], counting a folder that could not be listed in `unlistable`.
fn listed(dir: &std::path::Path, unlistable: &mut usize) -> Vec<std::fs::DirEntry> {
    entries(dir).unwrap_or_else(|| {
        *unlistable += 1;
        Vec::new()
    })
}

/// The entries named `name` ignoring ASCII case, sorted (Wine would read only one of
/// several), as `discover::find_children` finds them.
fn named(entries: Vec<std::fs::DirEntry>, name: &str) -> Vec<PathBuf> {
    let mut matches: Vec<PathBuf> = entries
        .iter()
        .filter(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        })
        .map(std::fs::DirEntry::path)
        .collect();
    matches.sort();
    matches
}

/// The folders among `entries` (symlinks to folders included), by name. A link that
/// leads nowhere may be an account folder on a drive that is not mounted: it is counted
/// in `unlistable`, never passed over as a file.
fn dirs(entries: Vec<std::fs::DirEntry>, unlistable: &mut usize) -> Vec<(String, PathBuf)> {
    let mut folders = Vec::new();
    for entry in entries {
        let path = entry.path();
        match std::fs::metadata(&path) {
            Ok(meta) if meta.is_dir() => {
                if let Ok(name) = entry.file_name().into_string() {
                    folders.push((name, path));
                }
            }
            Ok(_) => {}
            Err(_) => *unlistable += usize::from(path.is_symlink()),
        }
    }
    folders
}

/// The names in `dir` that are not folders, sorted; `None` when it is there and cannot
/// be listed.
fn file_names(dir: &std::path::Path) -> Option<Vec<String>> {
    let mut names: Vec<String> = entries(dir)?
        .iter()
        .filter(|e| e.file_type().is_ok_and(|t| !t.is_dir()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    Some(names)
}

fn fingerprint(names: &[String]) -> String {
    let mut hasher = Sha256::new();
    for name in names {
        hasher.update(name.as_bytes());
        hasher.update(b"\n");
    }
    let hex: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("sha256:{hex}")
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// A client with `accounts` account folders, each with an account-wide
    /// `SavedVariables/` holding `files`.
    fn make_client(accounts: &[&str], files: &[&str]) -> (tempfile::TempDir, ClientPaths) {
        let dir = tempfile::tempdir().unwrap();
        for account in accounts {
            let sv = dir
                .path()
                .join("WTF/Account")
                .join(account)
                .join("SavedVariables");
            fs::create_dir_all(&sv).unwrap();
            for file in files {
                fs::write(sv.join(file), b"\r\nBugGrabberDB = {\r\n}\r\n").unwrap();
            }
        }
        let paths = ClientPaths::new(fs::canonicalize(dir.path()).unwrap());
        (dir, paths)
    }

    fn declared(folders: &[&str]) -> Vec<Declared> {
        folders
            .iter()
            .map(|f| Declared {
                folder: (*f).to_owned(),
            })
            .collect()
    }

    #[test]
    fn bug_grabber_files_are_found_per_account_and_embedded_ones_by_their_toc() {
        let (_dir, client) = make_client(
            &["FAKEACCT", "OTHERACCT"],
            &["!BugGrabber.lua", "bdUI.lua", "Details.lua"],
        );
        let found = locate_in(&client, true, &declared(&["bdUI"]));
        let files: Vec<(usize, &str)> = found
            .files
            .iter()
            .map(|f| (f.account, f.folder.as_str()))
            .collect();
        assert_eq!(
            files,
            [
                (1, "!BugGrabber"),
                (1, "bdUI"),
                (2, "!BugGrabber"),
                (2, "bdUI")
            ]
        );
        assert_eq!(
            (found.capture, found.coverage),
            (Capture::BugGrabber, Coverage::Complete)
        );
        assert_eq!(found.listings.len(), 2);
        // A database BugGrabber left behind is read without the folder.
        let left = locate_in(&client, false, &[]);
        assert_eq!((left.files.len(), left.capture), (2, Capture::BugGrabber));
    }

    #[test]
    fn a_client_without_bug_grabber_captures_nothing() {
        let (_dir, client) = make_client(&["FAKEACCT"], &["Details.lua"]);
        let found = locate_in(&client, false, &[]);
        assert!(found.files.is_empty());
        assert_eq!(found.capture, Capture::None);
        let (_none, bare) = make_client(&[], &[]);
        assert_eq!(locate_in(&bare, false, &[]).capture, Capture::None);
        assert_eq!(locate_in(&bare, true, &[]).capture, Capture::BugGrabber);
    }

    #[test]
    fn a_symlinked_or_two_spelled_folder_is_skipped_and_counted() {
        let (dir, client) = make_client(&["FAKEACCT"], &["!BugGrabber.lua"]);
        let outside = tempfile::tempdir().unwrap();
        let elsewhere = outside.path().join("SavedVariables");
        fs::create_dir_all(&elsewhere).unwrap();
        fs::write(elsewhere.join("!BugGrabber.lua"), b"x").unwrap();
        let linked = dir.path().join("WTF/Account/LINKED");
        fs::create_dir_all(&linked).unwrap();
        std::os::unix::fs::symlink(&elsewhere, linked.join("SavedVariables")).unwrap();
        let twice = dir.path().join("WTF/Account/TWICE");
        fs::create_dir_all(twice.join("SavedVariables")).unwrap();
        fs::create_dir_all(twice.join("savedvariables")).unwrap();
        let found = locate_in(&client, true, &[]);
        assert_eq!(
            found.skipped,
            Skipped {
                symlinked: 1,
                two_spellings: 2,
                unlistable: 0,
            }
        );
        let accounts: Vec<usize> = found.files.iter().map(|f| f.account).collect();
        assert_eq!(
            accounts,
            [1],
            "FAKEACCT sorts first; the others are skipped"
        );
    }

    /// `dir` with mode 000 while `seen` runs, when this user cannot list it then (root
    /// lists it anyway, and the case cannot be made).
    fn closed<T>(dir: &std::path::Path, seen: impl FnOnce() -> T) -> Option<T> {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o000)).unwrap();
        let out = fs::read_dir(dir).is_err().then(seen);
        fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).unwrap();
        out
    }

    /// omad-lt1c6: a folder on the way to the files that is there and cannot be listed
    /// is counted, and the walk then did not cover the client. One that is not there, or
    /// a name that is no folder, is nothing to look into.
    #[test]
    fn a_folder_that_cannot_be_listed_is_counted_and_the_walk_is_not_whole() {
        let (dir, client) = make_client(&["FAKEACCT", "OTHERACCT"], &["!BugGrabber.lua"]);
        let whole = locate_in(&client, false, &[]);
        assert_eq!((whole.files.len(), whole.skipped.unlistable), (2, 0));
        assert!(whole.covered());
        // (the folder closed, the files still found)
        for (folder, files) in [
            ("WTF", 0),
            ("WTF/Account", 0),
            ("WTF/Account/FAKEACCT", 1),
            ("WTF/Account/FAKEACCT/SavedVariables", 1),
        ] {
            let Some(found) = closed(&dir.path().join(folder), || locate_in(&client, false, &[]))
            else {
                return;
            };
            assert_eq!(
                (found.files.len(), found.skipped.unlistable),
                (files, 1),
                "{folder}"
            );
            assert!(!found.covered(), "{folder}");
            // The bound is not what cut it, and nothing found is still no capture.
            assert_eq!(found.coverage, Coverage::Complete, "{folder}");
            assert_eq!(
                found.capture == Capture::None,
                files == 0,
                "{folder}: {found:?}"
            );
            assert_eq!(found.listings.len(), files, "{folder}");
        }
    }

    #[test]
    fn a_folder_that_is_not_there_is_not_one_that_could_not_be_listed() {
        // No client folder, no `WTF`, an account without `SavedVariables`, and names
        // that are files where a folder would be.
        let (dir, client) = make_client(&["FAKEACCT"], &[]);
        fs::remove_dir(dir.path().join("WTF/Account/FAKEACCT/SavedVariables")).unwrap();
        fs::write(dir.path().join("WTF/Account/notes.txt"), b"x").unwrap();
        fs::create_dir_all(dir.path().join("WTF/Account/FILEACCT")).unwrap();
        fs::write(dir.path().join("WTF/Account/FILEACCT/SavedVariables"), b"x").unwrap();
        let found = locate_in(&client, false, &[]);
        assert_eq!((found.skipped.unlistable, found.accounts), (0, 2));
        assert!(found.covered());
        let (bare, no_wtf) = make_client(&[], &[]);
        assert!(locate_in(&no_wtf, false, &[]).covered());
        let gone = ClientPaths::new(bare.path().join("no-such-client"));
        assert!(locate_in(&gone, false, &[]).covered());
        let file_for_wtf = tempfile::tempdir().unwrap();
        fs::write(file_for_wtf.path().join("WTF"), b"x").unwrap();
        let odd = ClientPaths::new(file_for_wtf.path());
        assert_eq!(locate_in(&odd, false, &[]).skipped.unlistable, 0);
    }

    /// A link that leads nowhere is there and cannot be looked into: `WTF` itself, or an
    /// account folder linked to a drive that is not mounted. A link to a file is no
    /// folder.
    #[test]
    fn a_link_that_leads_nowhere_counts_as_a_folder_that_could_not_be_listed() {
        use std::os::unix::fs::symlink;
        let (dir, client) = make_client(&["FAKEACCT"], &["!BugGrabber.lua"]);
        let accounts = dir.path().join("WTF/Account");
        symlink(dir.path().join("unmounted/ACCT"), accounts.join("LINKED")).unwrap();
        fs::write(dir.path().join("a-file"), b"x").unwrap();
        symlink(dir.path().join("a-file"), accounts.join("TOAFILE")).unwrap();
        let found = locate_in(&client, false, &[]);
        assert_eq!((found.files.len(), found.skipped.unlistable), (1, 1));
        assert!(!found.covered());

        let dead = tempfile::tempdir().unwrap();
        symlink(dead.path().join("unmounted/WTF"), dead.path().join("WTF")).unwrap();
        let found = locate_in(&ClientPaths::new(dead.path()), true, &[]);
        assert_eq!((found.files.len(), found.skipped.unlistable), (0, 1));
    }

    #[test]
    fn the_walk_stops_at_its_bounds_and_says_so() {
        let names: Vec<String> = (0..40).map(|i| format!("ACCOUNT{i:02}")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let (_dir, client) = make_client(&refs, &["!BugGrabber.lua"]);
        let found = locate_in(&client, true, &[]);
        assert_eq!(
            found.coverage,
            Coverage::Truncated {
                accounts: ERRORS_MAX_ACCOUNTS,
                files: ERRORS_MAX_ACCOUNTS
            }
        );
        assert_eq!(found.files.len(), ERRORS_MAX_ACCOUNTS);

        let stems: Vec<String> = (0..70).map(|i| format!("Pack{i:02}")).collect();
        let files: Vec<String> = stems.iter().map(|s| format!("{s}.lua")).collect();
        let file_refs: Vec<&str> = files.iter().map(String::as_str).collect();
        let (_many, client) = make_client(&["FAKEACCT"], &file_refs);
        let stem_refs: Vec<&str> = stems.iter().map(String::as_str).collect();
        let found = locate_in(&client, true, &declared(&stem_refs));
        assert_eq!(found.files.len(), ERRORS_MAX_FILES);
        assert_eq!(
            found.coverage,
            Coverage::Truncated {
                accounts: 1,
                files: ERRORS_MAX_FILES
            }
        );
    }

    #[test]
    fn the_listing_fingerprint_follows_the_file_set_only() {
        let (dir, client) = make_client(&["FAKEACCT"], &["!BugGrabber.lua", "Foo.lua"]);
        let sv = dir.path().join("WTF/Account/FAKEACCT/SavedVariables");
        let print = || {
            locate_in(&client, true, &[]).listings[0]
                .fingerprint
                .clone()
        };
        let before = print();
        fs::write(sv.join("Foo.lua"), b"changed content").unwrap();
        let file = fs::File::options()
            .write(true)
            .open(sv.join("Foo.lua"))
            .unwrap();
        file.set_modified(std::time::SystemTime::UNIX_EPOCH)
            .unwrap();
        assert_eq!(print(), before, "content and times do not count");
        fs::write(sv.join("Bar.lua"), b"x").unwrap();
        let added = print();
        assert_ne!(added, before);
        fs::remove_file(sv.join("Bar.lua")).unwrap();
        assert_eq!(print(), before);
        assert!(before.starts_with("sha256:"));
    }

    #[test]
    fn no_account_name_is_printed() {
        let (_dir, client) = make_client(&["FAKEACCT"], &["!BugGrabber.lua"]);
        let found = locate_in(&client, true, &[]);
        let text = format!("{found:?}");
        assert!(!text.contains("FAKEACCT"), "{text}");
        assert!(text.contains("account: 1"), "{text}");
    }
}
