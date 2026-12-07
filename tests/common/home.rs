//! End-to-end runs of the binary: synthetic clients in one Wine prefix, a replayed HTTP
//! fixture scenario (`OMADDONS_HTTP_FIXTURES`) and, optionally, a fake `/proc`
//! (`OMADDONS_PROC_ROOT`) with a running client.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::env::TestEnv;
use super::http::{Asset, gh_latest, gh_release_v, paths};
use super::procfs::FakeProc;
use super::trees::{BattlenetRoot, CustomRoot, Prefix};

/// Synthetic clients in one Wine prefix, a fixture scenario and, optionally, a fake
/// `/proc`.
pub struct Home {
    pub env: TestEnv,
    pub root: PathBuf,
    pub prefix: PathBuf,
    pub http: PathBuf,
    pub proc: Option<PathBuf>,
}

impl Home {
    /// A Battle.net root holding `products` (product codes).
    pub fn new(products: &[&str]) -> Self {
        Self::in_env(TestEnv::new(), products)
    }

    /// [`Home::new`] in a new tempdir under `parent`, removed with the home.
    pub fn new_in(parent: &Path, products: &[&str]) -> Self {
        Self::in_env(TestEnv::new_in(parent), products)
    }

    /// [`Home::new`] at `root`, which is kept (`argc bench`'s home).
    pub fn at(root: &Path, products: &[&str]) -> Self {
        Self::in_env(TestEnv::at(root), products)
    }

    fn in_env(env: TestEnv, products: &[&str]) -> Self {
        let prefix = Prefix::new(&env, "battlenet");
        let mut root = BattlenetRoot::at(prefix.wow_root());
        for code in products {
            root = root.product(code);
        }
        let root = root.build();
        let http = env.root().join("http");
        fs::create_dir_all(&http).unwrap();
        Self {
            root,
            prefix: prefix.path().to_path_buf(),
            http,
            proc: None,
            env,
        }
    }

    /// A product's client dir (`_retail_`, `_classic_`, …).
    pub fn client(&self, folder: &str) -> PathBuf {
        self.root.join(folder)
    }

    pub fn addons(&self, folder: &str) -> PathBuf {
        self.client(folder).join("Interface/AddOns")
    }

    /// What Battle.net does to `folder` when it uninstalls `product` (`wow`,
    /// `wow_classic`, …): its `.build.info` row goes, and every file but `Interface/`
    /// (omaddons' own data and the AddOns), leaving fonts, a loader DLL and Proton's
    /// shader cache, as it did on the development machine (omad-launch-week-fixes-bmcx.1).
    pub fn uninstall(&self, folder: &str, product: &str) {
        let build_info = self.root.join(".build.info");
        let before = fs::read_to_string(&build_info).unwrap();
        let row_end = format!("|{product}");
        let kept: String = before
            .lines()
            .filter(|line| !line.ends_with(&row_end))
            .map(|line| format!("{line}\n"))
            .collect();
        assert_ne!(kept, before, "{product} had a .build.info row");
        fs::write(&build_info, kept).unwrap();
        let dir = self.client(folder);
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.file_name().is_some_and(|n| n == "Interface") {
                continue;
            }
            if path.is_dir() {
                fs::remove_dir_all(&path).unwrap();
            } else {
                fs::remove_file(&path).unwrap();
            }
        }
        fs::create_dir_all(dir.join("Fonts")).unwrap();
        fs::write(dir.join("Wow_loader.dll"), "MZ").unwrap();
        fs::write(dir.join("vkd3d-proton.cache"), "").unwrap();
    }

    /// `<state>/omaddons`.
    pub fn state(&self) -> PathBuf {
        self.env.state().join("omaddons")
    }

    /// `<cache>/omaddons/releases.json`, the release memo.
    pub fn memo(&self) -> PathBuf {
        self.env.cache().join("omaddons/releases.json")
    }

    /// Writes `memo` as the release memo (built with `common::memo`, whose entries carry
    /// chosen `fetched_at` times).
    pub fn seed_memo(&self, memo: &omaddons::state::memo::ReleaseMemo) {
        let path = self.memo();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, omaddons::state::store::encode(memo).unwrap()).unwrap();
    }

    /// A fresh fixture scenario; later runs replay it.
    pub fn scenario(&mut self, name: &str) -> PathBuf {
        self.http = self.env.root().join(name);
        fs::create_dir_all(&self.http).unwrap();
        self.http.clone()
    }

    /// Installs `old` (a tag and its assets) of the repository at `base`
    /// (`https://github.com/o/r`, installed as `gh:o/r`) on each target id with the
    /// binary, then switches to a fresh scenario where both tags exist and
    /// `releases/latest` points at `new`; returns its directory. Each scenario starts as
    /// a copy of the current one, so earlier fixtures (other addons) keep answering.
    /// The release memo is then aged by a day, as if the install had happened
    /// yesterday, so the next check asks the source again (candidate facts are kept).
    pub fn installed_behind(
        &mut self,
        base: &str,
        old: (&str, &[Asset<'_>]),
        new: (&str, &[Asset<'_>]),
        targets: &[&str],
    ) -> PathBuf {
        let r = format!("gh:{}", base.trim_start_matches("https://github.com/"));
        let installing = self.next_scenario();
        gh_release_v(&installing, base, old.0, old.1);
        gh_latest(&installing, base, old.0);
        for target in targets {
            self.run(&["install", &r, "-t", target]).expect(0);
        }
        let behind = self.next_scenario();
        gh_release_v(&behind, base, new.0, new.1);
        gh_latest(&behind, base, new.0);
        let (mut memo, _) = omaddons::state::memo::load(&paths(&self.env));
        for entry in memo.entries.values_mut() {
            // As if fetched a day ago: each release first seen then too (RG-50).
            let day = jiff::SignedDuration::from_hours(24);
            entry.fetched_at -= day;
            for seen in &mut entry.seen_releases {
                seen.first_seen_at -= day;
            }
        }
        self.seed_memo(&memo);
        behind
    }

    /// Writes `text` as `<config>/omaddons/addons.toml`, the default desired-state file;
    /// returns its path.
    pub fn write_desired(&self, text: &str) -> PathBuf {
        let path = self.env.config().join("omaddons/addons.toml");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    /// Builds the custom client `root` and registers it with `omaddons targets add`;
    /// returns its client dir. Build it under this home's tempdir
    /// (`CustomRoot::at(home.env.root().join("pserver"))`).
    pub fn with_custom(&mut self, root: CustomRoot) -> PathBuf {
        let dir = root.build();
        assert!(
            dir.starts_with(self.env.root()),
            "{} is outside the home",
            dir.display()
        );
        self.run(&["targets", "add", &dir.display().to_string()])
            .expect(0);
        dir
    }

    /// Adds the committed scenario `tests/fixtures/http/<name>/` to this home's fixtures
    /// (a recording of a live server, as `common::http::scenario` names it).
    pub fn serve_recorded(&self, name: &str) {
        copy_dir(&super::http::scenario(name), &self.http);
    }

    /// A fresh scenario holding a copy of the current one's fixtures.
    pub fn next_scenario(&mut self) -> PathBuf {
        let mut n = 1;
        while self.env.root().join(format!("http-{n}")).exists() {
            n += 1;
        }
        let dir = self.env.root().join(format!("http-{n}"));
        copy_dir(&self.http, &dir);
        self.http = dir.clone();
        dir
    }

    /// `<cache>/omaddons/inflight`: the in-flight locks of planning, release checks and
    /// dry runs, non-empty while a command plans.
    pub fn planning_locks(&self) -> PathBuf {
        self.env.cache().join("omaddons/inflight")
    }

    /// A retail client process in the fake `/proc`.
    pub fn retail_running(&mut self) {
        self.client_running("_retail_", "Wow.exe");
    }

    /// The Battle.net client in `folder` (`_anniversary_`) runs as `exe` in the prefix,
    /// and nothing else does.
    pub fn client_running(&mut self, folder: &str, exe: &str) {
        let prefix = self.prefix.display().to_string();
        let path = format!("C:\\Program Files (x86)\\World of Warcraft\\{folder}\\{exe}");
        let proc = FakeProc::new(self.env.root().join("proc")).process(
            4242,
            true,
            exe,
            &[&path],
            &[("WINEPREFIX", &prefix)],
        );
        self.proc = Some(proc.root().to_path_buf());
    }

    /// Whether a client runs cannot be told: the fake `/proc` cannot be listed.
    pub fn running_unknown(&mut self) {
        self.proc = Some(self.env.root().join("proc-unlistable"));
    }

    /// No client runs any more.
    pub fn nothing_running(&mut self) {
        let empty = self.env.root().join("proc-empty");
        fs::create_dir_all(&empty).unwrap();
        self.proc = Some(empty);
    }

    /// Runs `omaddons <args> --json`.
    pub fn run(&self, args: &[&str]) -> Run {
        let mut argv: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        argv.push("--json".to_owned());
        self.exec(&argv)
    }

    /// Runs `omaddons <args>` verbatim.
    pub fn exec(&self, args: &[String]) -> Run {
        self.exec_with(args, &[])
    }

    /// Runs `omaddons <args>` with extra environment variables (`OMADDONS_FAILPOINTS`).
    /// A process killed by a signal (a failpoint `abort`) reports code -1.
    pub fn exec_with(&self, args: &[String], extra: &[(&str, &str)]) -> Run {
        let output = self.std_command(args, extra).output().unwrap();
        Run {
            argv: args.to_vec(),
            code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8(output.stdout).unwrap(),
            stderr: String::from_utf8(output.stderr).unwrap(),
        }
    }

    /// Starts `omaddons <args> --json` in the background.
    pub fn spawn(&self, args: &[&str], extra: &[(&str, &str)]) -> std::process::Child {
        let mut argv: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        argv.push("--json".to_owned());
        self.std_command(&argv, extra)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    }

    /// Runs `omaddons <args>` with `input` piped to its standard input and extra
    /// environment variables.
    pub fn exec_input(&self, args: &[String], extra: &[(&str, &str)], input: &[u8]) -> Run {
        use std::io::Write as _;
        use std::process::Stdio;
        let mut child = self
            .std_command(args, extra)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // Written, then closed by the drop.
        child.stdin.take().unwrap().write_all(input).unwrap();
        let output = child.wait_with_output().unwrap();
        Run {
            argv: args.to_vec(),
            code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8(output.stdout).unwrap(),
            stderr: String::from_utf8(output.stderr).unwrap(),
        }
    }

    /// The command a run executes: the binary with this home's environment.
    pub fn std_command(&self, args: &[String], extra: &[(&str, &str)]) -> std::process::Command {
        let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_omaddons"));
        self.env.apply_to(&mut cmd);
        cmd.env("OMADDONS_HTTP_FIXTURES", &self.http);
        if let Some(proc) = &self.proc {
            cmd.env("OMADDONS_PROC_ROOT", proc);
        }
        for (key, value) in extra {
            cmd.env(key, value);
        }
        cmd.args(args);
        cmd
    }
}

/// Copies the tree at `from` to `to` (which must not exist yet).
fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for item in fs::read_dir(from).unwrap() {
        let item = item.unwrap();
        let target = to.join(item.file_name());
        if item.file_type().unwrap().is_dir() {
            copy_dir(&item.path(), &target);
        } else {
            fs::copy(item.path(), target).unwrap();
        }
    }
}

/// Registers a custom client of `version` (major, minor, patch, build) in `home`, built
/// at `dir` under its root: a 3.3.5a, 2.4.3, 1.12.1 or 4.3.4 private-server client by
/// its version. Returns its target id.
pub fn legacy(home: &mut Home, dir: &str, version: (u16, u16, u16, u16)) -> String {
    let (major, minor, patch, build) = version;
    let root = CustomRoot::at(home.env.root().join(dir)).version(major, minor, patch, build);
    let client = home.with_custom(root);
    let targets = home.run(&["targets"]).expect(0);
    targets["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| {
            t["client_dir"]
                .as_str()
                .is_some_and(|d| Path::new(d) == client)
        })
        .and_then(|t| t["id"].as_str())
        .unwrap()
        .to_owned()
}

/// The finished background run of [`Home::spawn`].
pub fn wait(child: std::process::Child, argv: &[&str]) -> Run {
    let output = child.wait_with_output().unwrap();
    Run {
        argv: argv.iter().map(|a| (*a).to_owned()).collect(),
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr).unwrap(),
    }
}

/// One finished run.
pub struct Run {
    pub argv: Vec<String>,
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl Run {
    /// The one stdout envelope; every stderr line must be NDJSON.
    pub fn envelope(&self) -> Value {
        assert_eq!(
            self.stdout.lines().count(),
            1,
            "one envelope\n{}",
            self.context()
        );
        for line in self.stderr.lines() {
            assert!(
                serde_json::from_str::<Value>(line).is_ok(),
                "stderr is NDJSON\n{}",
                self.context()
            );
        }
        serde_json::from_str(&self.stdout).unwrap()
    }

    /// The envelope, asserting the exit code.
    pub fn expect(&self, code: i32) -> Value {
        assert_eq!(self.code, code, "{}", self.context());
        self.envelope()
    }

    pub fn context(&self) -> String {
        format!(
            "argv: {:?}\nexit: {}\nstdout: {}\nstderr: {}",
            self.argv, self.code, self.stdout, self.stderr
        )
    }
}
