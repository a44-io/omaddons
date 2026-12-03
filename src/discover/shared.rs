//! Targets that share one AddOns directory, such as an `Interface/AddOns` symlinked
//! between two Classic clients. Each target keeps its own records and files index, so
//! a folder one of them records is class `shared` on the others, which never adopt,
//! replace or remove it. `status` warns (`target_addons_shared`); M4's doctor reports the
//! same groups.
//!
//! Either client changes the directory. The one whose `Interface/AddOns` is the link
//! writes outside its own client dir to do so, which the write-scope table admits only
//! for a link to another client's own AddOns directory ([`linked_addons`],
//! [`linked_holder`]); a link that leads anywhere else is never written through.
//!
//! Read-only: each AddOns directory is resolved with `canonicalize` only to compare it.

use std::path::{Component, Path, PathBuf};

use crate::model::Target;
use crate::state::paths::ClientPaths;

/// Targets whose AddOns directories resolve to one directory, or one inside another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedAddons {
    /// The outermost resolved directory of the group.
    pub path: PathBuf,
    /// Target ids, in the order given.
    pub targets: Vec<String>,
}

/// The other targets among `all` whose AddOns directory is the very directory
/// `target`'s is (a symlink to it, or the other way round): siblings that must not
/// record one folder twice. One directory inside another is not that kind of sharing
/// (`status` still warns about it). A missing AddOns directory has no siblings.
pub fn siblings<'a>(target: &Target, all: impl IntoIterator<Item = &'a Target>) -> Vec<&'a Target> {
    let Ok(mine) = std::fs::canonicalize(target.addons_dir()) else {
        return Vec::new();
    };
    all.into_iter()
        .filter(|t| t.client_dir != target.client_dir)
        .filter(|t| std::fs::canonicalize(t.addons_dir()).is_ok_and(|p| p == mine))
        .collect()
}

/// Where the AddOns directory of the client at `client_dir` really is, when that is not
/// in the client itself: `Interface/AddOns`, or `Interface`, is a link leading
/// elsewhere. Canonical. `None` for a client's own directory, however its parts are
/// spelled; one that does not exist yet is judged by where it would be created.
///
/// The filesystem writer follows no link out of a client, so a change of such a client's
/// folders needs this directory admitted ([`linked_holder`] says when it may be).
pub fn linked_addons(client_dir: &Path) -> Option<PathBuf> {
    let addons = ClientPaths::new(client_dir).addons();
    let resolved = std::fs::canonicalize(&addons).ok().or_else(|| {
        let interface = std::fs::canonicalize(addons.parent()?).ok()?;
        Some(interface.join(addons.file_name()?))
    })?;
    let own = std::fs::canonicalize(client_dir).ok()?;
    let inside = resolved.strip_prefix(&own).is_ok_and(|below| {
        let parts: Vec<_> = below.components().collect();
        matches!(
            parts.as_slice(),
            [Component::Normal(interface), Component::Normal(addons)]
                if interface.eq_ignore_ascii_case("Interface") && addons.eq_ignore_ascii_case("AddOns")
        )
    });
    (!inside).then_some(resolved)
}

/// Whether the `Interface` of the client at `client_dir` is a directory of the client
/// itself, so that its bookkeeping (`Interface/.omaddons/`: stage, snapshots, trash) is
/// in the client. With `Interface` itself a link that bookkeeping would be another
/// directory's, which nothing admits.
pub fn own_interface(client_dir: &Path) -> bool {
    let interface = std::fs::canonicalize(ClientPaths::new(client_dir).interface());
    let own = std::fs::canonicalize(client_dir);
    matches!((interface, own), (Ok(interface), Ok(own)) if interface.parent() == Some(own.as_path()))
}

/// The client among `all` whose own AddOns directory `linked` is (a directory
/// [`linked_addons`] returned): the one `target` shares it with by a link, and whose
/// directory omaddons already writes. `None` when the link leads to no client's own
/// AddOns directory, which omaddons never writes through, and when the link is
/// `target`'s `Interface` and not its `AddOns` ([`own_interface`]).
pub fn linked_holder<'a>(
    target: &Target,
    linked: &Path,
    all: impl IntoIterator<Item = &'a Target>,
) -> Option<&'a Target> {
    if !own_interface(&target.client_dir) {
        return None;
    }
    siblings(target, all).into_iter().find(|sibling| {
        linked_addons(&sibling.client_dir).is_none()
            && std::fs::canonicalize(sibling.addons_dir()).is_ok_and(|own| own == linked)
    })
}

/// [`linked_holder`] by the path alone, for journal recovery, which knows no clients: the
/// directory `dir` such that `linked` is `<dir>/Interface/AddOns` and is `dir`'s own
/// AddOns directory. Whether a client lives there is the caller's to ask (its target
/// marker).
pub fn linked_holder_dir(linked: &Path) -> Option<PathBuf> {
    let interface = linked.parent()?;
    let dir = interface.parent()?;
    let named = linked.file_name()?.eq_ignore_ascii_case("AddOns")
        && interface.file_name()?.eq_ignore_ascii_case("Interface");
    let own = named
        && linked_addons(dir).is_none()
        && std::fs::canonicalize(ClientPaths::new(dir).addons()).is_ok_and(|own| own == linked);
    own.then(|| dir.to_path_buf())
}

/// Every group of two or more `targets` sharing an AddOns directory. A target whose
/// AddOns directory does not exist (a never-launched client) shares nothing.
pub fn shared_addons<'a>(targets: impl IntoIterator<Item = &'a Target>) -> Vec<SharedAddons> {
    // Each group's outermost directory and its members, by their place in `targets`.
    let mut groups: Vec<(PathBuf, Vec<(usize, String)>)> = Vec::new();
    for (index, target) in targets.into_iter().enumerate() {
        let Ok(resolved) = std::fs::canonicalize(target.addons_dir()) else {
            continue;
        };
        let mut merged = (resolved, vec![(index, target.id.clone())]);
        // A directory can link groups that did not overlap before (one holding two
        // others), and a widened group can reach another: merge until none overlaps.
        while let Some(at) = groups
            .iter()
            .position(|(path, _)| path.starts_with(&merged.0) || merged.0.starts_with(path))
        {
            let (path, members) = groups.swap_remove(at);
            if path.components().count() < merged.0.components().count() {
                merged.0 = path;
            }
            merged.1.extend(members);
        }
        groups.push(merged);
    }
    let mut shared: Vec<(usize, SharedAddons)> = groups
        .into_iter()
        .filter(|(_, members)| members.len() > 1)
        .map(|(path, mut members)| {
            members.sort();
            let first = members.first().map_or(0, |(index, _)| *index);
            let targets = members.into_iter().map(|(_, id)| id).collect();
            (first, SharedAddons { path, targets })
        })
        .collect();
    shared.sort_by_key(|(first, _)| *first);
    shared.into_iter().map(|(_, group)| group).collect()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;
    use std::path::Path;

    use super::*;

    /// A target `id` whose client dir is `dir`.
    fn target(id: &str, dir: &Path) -> Target {
        let mut t = crate::engine::testing::target(dir);
        t.id = id.to_owned();
        t
    }

    #[test]
    fn a_symlinked_addons_dir_is_one_group_and_the_rest_share_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let shared = root.join("shared-addons");
        std::fs::create_dir_all(&shared).unwrap();
        let era = root.join("wow/_classic_era_");
        let anniversary = root.join("wow/_anniversary_");
        let retail = root.join("wow/_retail_");
        let linked = root.join("wow/_ptr_");
        for client in [&era, &anniversary, &linked] {
            std::fs::create_dir_all(client.join("Interface")).unwrap();
        }
        symlink(&shared, era.join("Interface/AddOns")).unwrap();
        symlink(&shared, anniversary.join("Interface/AddOns")).unwrap();
        std::fs::create_dir_all(retail.join("Interface/AddOns")).unwrap();
        // A link to a directory no other target uses.
        let elsewhere = root.join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        symlink(&elsewhere, linked.join("Interface/AddOns")).unwrap();
        let fresh = root.join("wow/_beta_");
        std::fs::create_dir_all(&fresh).unwrap();

        let targets = [
            target("era", &era),
            target("retail", &retail),
            target("anniversary", &anniversary),
            target("ptr", &linked),
            target("beta", &fresh),
        ];
        let groups = shared_addons(&targets);
        assert_eq!(
            groups,
            [SharedAddons {
                path: std::fs::canonicalize(&shared).unwrap(),
                targets: vec!["era".into(), "anniversary".into()],
            }]
        );
        assert!(shared_addons(&targets[1..2]).is_empty());
    }

    /// Where a client's AddOns directory really is, and whose it is (omad-6p8q2): a
    /// client's own directory is no link however it is spelled or whether it exists; a
    /// link to another client's own AddOns directory names that client as its holder; a
    /// link anywhere else, a linked `Interface` included, has none.
    #[test]
    fn a_linked_addons_dir_is_held_by_the_client_whose_own_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let client = |name: &str| root.join("wow").join(name);
        let (era, anniversary, lower) = (client("era"), client("anniversary"), client("lower"));
        std::fs::create_dir_all(era.join("Interface/AddOns")).unwrap();
        std::fs::create_dir_all(anniversary.join("Interface")).unwrap();
        symlink(
            era.join("Interface/AddOns"),
            anniversary.join("Interface/AddOns"),
        )
        .unwrap();
        std::fs::create_dir_all(lower.join("interface/addons")).unwrap();
        // Never launched: no Interface yet.
        let fresh = client("fresh");
        std::fs::create_dir_all(&fresh).unwrap();
        // A link out of every client, one to a link, and a linked Interface.
        let elsewhere = root.join("elsewhere");
        std::fs::create_dir_all(elsewhere.join("AddOns")).unwrap();
        let (out, chained, whole) = (client("out"), client("chained"), client("whole"));
        for c in [&out, &chained] {
            std::fs::create_dir_all(c.join("Interface")).unwrap();
        }
        symlink(elsewhere.join("AddOns"), out.join("Interface/AddOns")).unwrap();
        symlink(
            anniversary.join("Interface/AddOns"),
            chained.join("Interface/AddOns"),
        )
        .unwrap();
        std::fs::create_dir_all(&whole).unwrap();
        symlink(&elsewhere, whole.join("Interface")).unwrap();

        for own in [&era, &lower, &fresh] {
            assert_eq!(linked_addons(own), None, "{}", own.display());
        }
        let eras = era.join("Interface/AddOns");
        assert_eq!(linked_addons(&anniversary), Some(eras.clone()));
        assert_eq!(linked_addons(&chained), Some(eras.clone()), "resolved");
        assert_eq!(linked_addons(&out), Some(elsewhere.join("AddOns")));
        assert_eq!(linked_addons(&whole), Some(elsewhere.join("AddOns")));

        let all = [
            target("era", &era),
            target("anniversary", &anniversary),
            target("chained", &chained),
            target("out", &out),
            target("whole", &whole),
        ];
        let holder = |of: &Target| {
            let linked = linked_addons(&of.client_dir).unwrap();
            linked_holder(of, &linked, &all).map(|t| t.id.as_str())
        };
        assert_eq!(holder(&all[1]), Some("era"));
        assert_eq!(holder(&all[2]), Some("era"), "never another linking client");
        // `out` and `whole` share a directory that is no client's own.
        assert_eq!(holder(&all[3]), None);
        assert_eq!(holder(&all[4]), None);
        // Without the holder among the known clients there is none.
        let linked = linked_addons(&anniversary).unwrap();
        assert!(linked_holder(&all[1], &linked, &all[1..]).is_none());
        // A whole Interface linked to Era's: the AddOns directory is Era's own, and the
        // bookkeeping beside it would be Era's too, so nobody holds it for this client.
        let twin = client("twin");
        std::fs::create_dir_all(&twin).unwrap();
        symlink(era.join("Interface"), twin.join("Interface")).unwrap();
        assert_eq!(linked_addons(&twin), Some(eras));
        assert!(own_interface(&anniversary) && !own_interface(&twin));
        let twin = target("twin", &twin);
        assert!(linked_holder(&twin, &linked, &all).is_none());
        // By the path alone, for recovery: only a directory's own Interface/AddOns.
        assert_eq!(linked_holder_dir(&linked), Some(era.clone()));
        assert_eq!(linked_holder_dir(&elsewhere.join("AddOns")), None);
        assert_eq!(linked_holder_dir(&root), None);
    }

    #[test]
    fn an_addons_dir_inside_another_is_shared() {
        let dir = tempfile::tempdir().unwrap();
        let outer = dir.path().join("a");
        std::fs::create_dir_all(outer.join("Interface/AddOns/Nested")).unwrap();
        let inner = dir.path().join("b");
        std::fs::create_dir_all(inner.join("Interface")).unwrap();
        symlink(
            outer.join("Interface/AddOns/Nested"),
            inner.join("Interface/AddOns"),
        )
        .unwrap();
        let groups = shared_addons(&[target("inner", &inner), target("outer", &outer)]);
        assert_eq!(groups.len(), 1);
        assert_eq!(
            groups[0].path,
            std::fs::canonicalize(outer.join("Interface/AddOns")).unwrap(),
            "the outermost directory"
        );
        assert_eq!(groups[0].targets, ["inner", "outer"]);
        // One inside another is not one directory: no siblings.
        let all = [target("inner", &inner), target("outer", &outer)];
        assert!(siblings(&all[0], &all).is_empty());
    }

    /// A directory holding two others joins them in one group, though neither of those
    /// overlapped the other before it came.
    #[test]
    fn one_directory_holding_two_others_is_one_group() {
        let dir = tempfile::tempdir().unwrap();
        let shared = dir.path().join("s/A");
        std::fs::create_dir_all(shared.join("X")).unwrap();
        std::fs::create_dir_all(shared.join("Y")).unwrap();
        let clients: Vec<_> = ["t1", "t2", "t3"]
            .iter()
            .map(|id| dir.path().join(id))
            .collect();
        for (client, to) in clients
            .iter()
            .zip([shared.join("X"), shared.join("Y"), shared.clone()])
        {
            std::fs::create_dir_all(client.join("Interface")).unwrap();
            symlink(to, client.join("Interface/AddOns")).unwrap();
        }
        let targets = [
            target("t1", &clients[0]),
            target("t2", &clients[1]),
            target("t3", &clients[2]),
        ];
        assert_eq!(
            shared_addons(&targets),
            [SharedAddons {
                path: std::fs::canonicalize(&shared).unwrap(),
                targets: vec!["t1".into(), "t2".into(), "t3".into()],
            }]
        );
    }

    #[test]
    fn siblings_share_the_very_directory() {
        let dir = tempfile::tempdir().unwrap();
        let era = dir.path().join("_classic_era_");
        let anniversary = dir.path().join("_anniversary_");
        let retail = dir.path().join("_retail_");
        let fresh = dir.path().join("_beta_");
        std::fs::create_dir_all(era.join("Interface/AddOns")).unwrap();
        std::fs::create_dir_all(anniversary.join("Interface")).unwrap();
        std::fs::create_dir_all(retail.join("Interface/AddOns")).unwrap();
        symlink(
            era.join("Interface/AddOns"),
            anniversary.join("Interface/AddOns"),
        )
        .unwrap();
        let all = [
            target("era", &era),
            target("anniversary", &anniversary),
            target("retail", &retail),
            target("beta", &fresh),
        ];
        let ids = |t: &Target| -> Vec<String> {
            siblings(t, &all).iter().map(|s| s.id.clone()).collect()
        };
        assert_eq!(ids(&all[0]), ["anniversary"]);
        assert_eq!(ids(&all[1]), ["era"]);
        assert!(ids(&all[2]).is_empty() && ids(&all[3]).is_empty());
    }
}
