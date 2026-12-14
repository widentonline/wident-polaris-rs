//! Whose an application's processes are.
//!
//! Polaris runs as a user of its own, never root. Each application's processes run as the user
//! that owns the application's folder: on Forge, the site's own isolated user, as its Horizon did.
//! When that user is not Polaris's, Polaris starts them through `sudo`, which one rule on the
//! server allows for every user but root:
//!
//! ```text
//! Defaults:polaris !syslog, !use_pty, !pam_session
//! polaris ALL=(ALL, !root) NOPASSWD:SETENV: ALL
//! ```
//!
//! Polaris itself refuses root and system users (below `POLARIS_MIN_UID`), so a site added later
//! needs no change on the server, and no folder of root's ever runs. The variables an application
//! gets, `POLARIS_KEY` among them, reach it through `sudo --preserve-env`, never its command line,
//! which every user on the server can read.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use nix::unistd::{Uid, User};
use tokio::process::Command;

/// The `sudo` Polaris runs other users' processes through.
pub const SUDO: &str = "/usr/bin/sudo";

/// The sudoers lines that let Polaris's user run applications as their own users.
pub const SUDOERS: &str =
    "Defaults:polaris !syslog, !use_pty, !pam_session\npolaris ALL=(ALL, !root) NOPASSWD:SETENV: ALL";

/// Who an application's processes run as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunAs {
    /// Polaris's own user owns the folder: its processes start directly.
    Polaris,
    /// Another user owns it: its processes start through `sudo`, as that user.
    User {
        uid: u32,
        gid: u32,
        name: String,
        home: PathBuf,
    },
}

/// Who the processes of the application in `dir` run as: the folder's owner.
///
/// # Errors
///
/// Fails when Polaris runs as root, when the folder cannot be read, and when it belongs to root
/// or to a system user, below `min_uid`.
pub fn resolve(dir: &Path, min_uid: u32) -> Result<RunAs, String> {
    let me = nix::unistd::geteuid();
    if me.is_root() {
        return Err(
            "Polaris runs as root. Run it as a user of its own, which starts each application as \
             its folder's owner (README, Running Polaris)."
                .to_owned(),
        );
    }

    let owner = std::fs::metadata(dir)
        .map_err(|error| format!("Polaris cannot read {}: {error}", dir.display()))?
        .uid();
    if owner == me.as_raw() {
        return Ok(RunAs::Polaris);
    }

    let user = User::from_uid(Uid::from_raw(owner)).ok().flatten();
    let shown = user
        .as_ref()
        .map_or_else(|| format!("uid {owner}"), |user| format!("{} (uid {owner})", user.name));
    if owner == 0 || owner < min_uid {
        return Err(format!(
            "{} belongs to {shown}. Polaris runs applications only as users from uid {min_uid} \
             (POLARIS_MIN_UID), never as root or a system user.",
            dir.display()
        ));
    }
    let user = user.ok_or_else(|| {
        format!(
            "{} belongs to uid {owner}, which has no account on this server.",
            dir.display()
        )
    })?;

    Ok(RunAs::User {
        uid: owner,
        gid: user.gid.as_raw(),
        name: user.name,
        home: user.dir,
    })
}

impl RunAs {
    /// A command that runs `program` with `arguments` in `dir` as this user, with `env` and none of
    /// Polaris's own variables.
    pub fn command(&self, program: &Path, arguments: &[String], dir: &Path, env: &[(String, String)]) -> Command {
        match self {
            Self::Polaris => {
                let mut command = Command::new(program);
                command
                    .args(arguments)
                    .current_dir(dir)
                    .env_clear()
                    .envs(env.iter().cloned());
                command
            }
            Self::User { uid, home, name, .. } => {
                let mut env: Vec<(String, String)> = env
                    .iter()
                    .filter(|(name, _)| !matches!(name.as_str(), "HOME" | "USER" | "LOGNAME"))
                    .cloned()
                    .collect();
                env.push(("HOME".to_owned(), home.display().to_string()));
                env.push(("USER".to_owned(), name.clone()));
                env.push(("LOGNAME".to_owned(), name.clone()));
                let kept = env.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(",");

                let mut command = Command::new(SUDO);
                command
                    .arg("-n")
                    .arg("-u")
                    .arg(format!("#{uid}"))
                    .arg(format!("--preserve-env={kept}"))
                    .arg("--")
                    .arg("/usr/bin/env")
                    .arg("-C")
                    .arg(dir)
                    .arg(program)
                    .args(arguments)
                    // Polaris's user may not enter the folder; `env -C` does, as its owner.
                    .current_dir("/")
                    .env_clear()
                    .envs(env);
                command
            }
        }
    }

    /// Sends `signal` (`TERM` or `KILL`) to `pid`, a process of this user's, without waiting.
    pub fn signal(&self, pid: u32, signal: &str) {
        match self {
            Self::Polaris => {
                let signal = if signal == "KILL" {
                    nix::sys::signal::Signal::SIGKILL
                } else {
                    nix::sys::signal::Signal::SIGTERM
                };
                if let Ok(pid) = i32::try_from(pid) {
                    let _ = nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), signal);
                }
            }
            Self::User { uid, .. } => {
                let spawned = Command::new(SUDO)
                    .args(["-n", "-u", &format!("#{uid}"), "--", "/usr/bin/kill"])
                    .arg(format!("-{signal}"))
                    .arg(pid.to_string())
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
                if let Ok(mut child) = spawned {
                    tokio::spawn(async move {
                        let _ = child.wait().await;
                    });
                }
            }
        }
    }

    /// Checks that `sudo` lets Polaris run processes as this user.
    ///
    /// # Errors
    ///
    /// Fails with the sudoers lines to add when it does not.
    pub async fn check(&self) -> Result<(), String> {
        let Self::User { uid, name, .. } = self else {
            return Ok(());
        };

        let output = Command::new(SUDO)
            .args(["-n", "-u", &format!("#{uid}"), "--", "/usr/bin/true"])
            .stdin(Stdio::null())
            .output()
            .await
            .map_err(|error| format!("Polaris could not run {SUDO}: {error}"))?;
        if output.status.success() {
            return Ok(());
        }

        Err(format!(
            "Polaris may not run processes as {name}: sudo said \"{}\". As root, put in \
             /etc/sudoers.d/polaris, once for every site:\n{SUDOERS}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }

    /// What the file at `path` holds, read as this user, or `None` when there is none.
    ///
    /// # Errors
    ///
    /// Fails when the file is there but cannot be read.
    pub async fn read(&self, path: &Path) -> Result<Option<String>, String> {
        let Self::User { uid, .. } = self else {
            return match std::fs::read_to_string(path) {
                Ok(text) => Ok(Some(text)),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(format!("Polaris cannot read {}: {error}", path.display())),
            };
        };

        let output = Command::new(SUDO)
            .args(["-n", "-u", &format!("#{uid}"), "--", "/usr/bin/cat", "--"])
            .arg(path)
            .stdin(Stdio::null())
            .output()
            .await
            .map_err(|error| format!("Polaris could not run {SUDO}: {error}"))?;
        if output.status.success() {
            return Ok(Some(String::from_utf8_lossy(&output.stdout).into_owned()));
        }
        let said = String::from_utf8_lossy(&output.stderr);
        if said.contains("No such file") {
            return Ok(None);
        }
        Err(format!("Polaris cannot read {}: {}", path.display(), said.trim()))
    }

    /// Checks that only this user, or root, can have written `path`: a file this user owns, or
    /// root when `by_root`, that no one else may change.
    ///
    /// # Errors
    ///
    /// Fails with what is wrong with the file.
    pub fn owns(&self, path: &Path, by_root: bool) -> Result<(), String> {
        let Self::User { uid, gid, name, .. } = self else {
            return Ok(());
        };
        let meta =
            std::fs::metadata(path).map_err(|error| format!("Polaris cannot read {}: {error}", path.display()))?;
        let (owner, shown, group) = if by_root {
            (0, "root", 0)
        } else {
            (*uid, name.as_str(), *gid)
        };

        if meta.uid() != owner {
            return Err(format!(
                "{} must belong to {shown}, as the application's folder does.",
                path.display()
            ));
        }
        let mode = meta.mode();
        if mode & 0o002 != 0 || (mode & 0o020 != 0 && meta.gid() != group) {
            return Err(format!(
                "{} may be changed by users other than {shown}.",
                path.display()
            ));
        }
        Ok(())
    }

    /// The process that is the application's, among `root` and its descendants: `root` itself
    /// when it is Polaris's own, or the first that runs as this user under `sudo`.
    pub fn worker(&self, root: u32) -> Option<u32> {
        match self {
            Self::Polaris => Some(root),
            Self::User { uid, .. } => first_of_user(root, *uid),
        }
    }
}

/// The first process, nearest `root` first, among `root` and its descendants whose real user is
/// `uid`.
#[cfg(target_os = "linux")]
fn first_of_user(root: u32, uid: u32) -> Option<u32> {
    let mut children: std::collections::HashMap<u32, Vec<u32>> = std::collections::HashMap::new();
    for entry in std::fs::read_dir("/proc").ok()?.filter_map(Result::ok) {
        let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<u32>().ok()) else {
            continue;
        };
        if let Some(parent) = parent_of(pid) {
            children.entry(parent).or_default().push(pid);
        }
    }

    let mut queue = std::collections::VecDeque::from([root]);
    while let Some(pid) = queue.pop_front() {
        if user_of(pid) == Some(uid) {
            return Some(pid);
        }
        queue.extend(children.get(&pid).into_iter().flatten().copied());
    }
    None
}

#[cfg(not(target_os = "linux"))]
fn first_of_user(_root: u32, _uid: u32) -> Option<u32> {
    None
}

/// A process's parent, from `/proc/<pid>/stat`.
#[cfg(target_os = "linux")]
fn parent_of(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The command's name, in parentheses, may hold spaces: the fields after it are split.
    let after = &stat[stat.rfind(')')? + 1..];
    after.split_whitespace().nth(1)?.parse().ok()
}

/// A process's real user, from `/proc/<pid>/status`.
#[cfg(target_os = "linux")]
fn user_of(pid: u32) -> Option<u32> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    status
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_of_polaris_s_own_runs_directly() {
        let dir = std::env::temp_dir();
        let mine = std::env::current_dir().unwrap();
        assert_eq!(resolve(&mine, 1000), Ok(RunAs::Polaris));
        // The temporary folder may be root's (on Linux, /tmp is), which is refused.
        if std::fs::metadata(&dir).unwrap().uid() == 0 {
            assert!(resolve(&dir, 1000).unwrap_err().contains("never as root"));
        }
    }

    #[test]
    fn a_root_folder_is_refused() {
        let refused = resolve(Path::new("/"), 1000).unwrap_err();
        assert!(refused.contains("never as root"), "{refused}");
    }

    #[test]
    fn another_user_runs_through_sudo_with_the_key_out_of_the_command_line() {
        let run_as = RunAs::User {
            uid: 1001,
            gid: 1001,
            name: "site".to_owned(),
            home: PathBuf::from("/home/site"),
        };
        let command = run_as.command(
            Path::new("/usr/bin/php8.4"),
            &["artisan".to_owned(), "queue:work".to_owned()],
            Path::new("/home/site/app"),
            &[
                ("POLARIS_KEY".to_owned(), "secret".to_owned()),
                ("HOME".to_owned(), "/home/polaris".to_owned()),
            ],
        );
        let command = command.as_std();
        let arguments = command
            .get_args()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect::<Vec<_>>();

        assert_eq!(command.get_program(), SUDO);
        assert_eq!(
            arguments,
            [
                "-n",
                "-u",
                "#1001",
                "--preserve-env=POLARIS_KEY,HOME,USER,LOGNAME",
                "--",
                "/usr/bin/env",
                "-C",
                "/home/site/app",
                "/usr/bin/php8.4",
                "artisan",
                "queue:work",
            ]
        );
        assert!(!arguments.iter().any(|argument| argument.contains("secret")));

        let env = command
            .get_envs()
            .filter_map(|(name, value)| Some((name.to_str()?.to_owned(), value?.to_str()?.to_owned())))
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(env.get("POLARIS_KEY").map(String::as_str), Some("secret"));
        assert_eq!(env.get("HOME").map(String::as_str), Some("/home/site"));
        assert_eq!(env.get("USER").map(String::as_str), Some("site"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn finds_its_own_process_by_user() {
        let me = std::process::id();
        let uid = nix::unistd::getuid().as_raw();
        assert_eq!(first_of_user(me, uid), Some(me));
        assert_eq!(parent_of(me), Some(nix::unistd::getppid().as_raw() as u32));
    }
}
