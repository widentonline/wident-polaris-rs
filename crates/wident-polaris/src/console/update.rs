use std::path::{Path, PathBuf};
use std::process::Command;

use laravel::console::{Console, clap};

use crate::release::{self, Release, Version};

/// Update Polaris to its newest release, after showing what that release changes and asking.
#[derive(clap::Parser)]
#[command(name = "update")]
pub struct UpdateCommand {
    /// Install this release, such as `v0.1.2`, in place of the newest.
    #[arg(long)]
    version: Option<String>,
    /// Only show what the release changes; install nothing.
    #[arg(long)]
    check: bool,
    /// Update without asking, as in a script. Read the release notes first.
    #[arg(long)]
    force: bool,
}

#[laravel::console::command]
impl UpdateCommand {
    async fn handle(self, console: &mut Console) -> laravel::Result<()> {
        let current = release::current();
        let release = Release::fetch(self.version.as_deref()).await?;
        let Some(target) = release.version() else {
            return Err(laravel::Error::msg(format!(
                "{} is not a version update installs.",
                release.tag_name
            )));
        };
        if release.draft || release.prerelease {
            return Err(laravel::Error::msg(format!(
                "{} is not a final release.",
                release.tag_name
            )));
        }

        if target == current {
            console.info(match self.version {
                Some(_) => format!("Polaris is v{current} already."),
                None => format!("Polaris is v{current}, the newest release."),
            });
            return Ok(());
        }
        if target < current && self.version.is_none() {
            console.info(format!(
                "Polaris is v{current}, newer than the newest release, v{target}."
            ));
            return Ok(());
        }

        describe(console, &release, current, target);

        let Some(archive) = release.archive() else {
            return Err(laravel::Error::msg(format!(
                "{} has no build for {} on {}: build Polaris from source instead (README, Running Polaris).",
                release.tag_name,
                std::env::consts::OS,
                std::env::consts::ARCH
            )));
        };
        let Some(checksums) = release.checksums() else {
            return Err(laravel::Error::msg(format!(
                "{} has no SHA256SUMS, so its build cannot be checked.",
                release.tag_name
            )));
        };

        if self.check {
            return Ok(());
        }

        let question = if target < current {
            format!("Go back from v{current} to v{target}?")
        } else {
            format!("Update Polaris from v{current} to v{target}?")
        };
        if !self.force && !console.confirm(question).default(false).await? {
            console.line("Nothing changed.");
            return Ok(());
        }

        let binary = std::env::current_exe()?.canonicalize()?;
        let folder = binary
            .parent()
            .ok_or_else(|| laravel::Error::msg("Polaris's binary has no folder."))?
            .to_path_buf();

        console.line(format!("Downloading {}…", archive.name));
        let bytes = release::download(archive).await?;
        let sums = release::download(checksums).await?;
        release::verify(&String::from_utf8_lossy(&sums), &archive.name, &bytes).map_err(laravel::Error::msg)?;
        console.info("The download matches the release's SHA256SUMS.");

        let staging = folder.join(".update");
        let fresh = unpack(&staging, &archive.name, &bytes)?;
        let serving = serving(&binary);

        let previous = folder.join("wident-polaris.old");
        std::fs::rename(&binary, &previous)?;
        if let Err(error) = std::fs::rename(&fresh, &binary) {
            std::fs::rename(&previous, &binary)?;
            return Err(error.into());
        }
        let _ = std::fs::remove_dir_all(&staging);
        console.info(format!(
            "v{target} is in place; v{current} is kept as wident-polaris.old."
        ));

        console.line("Running its migrations…");
        let migrated = Command::new(&binary).args(["migrate", "--force"]).status()?;
        if !migrated.success() {
            std::fs::rename(&binary, folder.join(format!("wident-polaris.v{target}")))?;
            std::fs::rename(&previous, &binary)?;
            return Err(laravel::Error::msg(format!(
                "v{target}'s migrations failed, so v{current} is back in place and still serving. \
                 The new binary is kept as wident-polaris.v{target}. Read the error above before trying again."
            )));
        }

        if serving.is_empty() {
            console.warn(format!(
                "No running `wident-polaris serve` was found: start it, or restart its daemon, to serve v{target}."
            ));
        } else {
            for pid in &serving {
                let _ = nix::sys::signal::kill(nix::unistd::Pid::from_raw(*pid), nix::sys::signal::Signal::SIGTERM);
            }
            console.info(format!(
                "Polaris is restarting: its workers finish the jobs they are on, then Supervisor starts it on v{target}."
            ));
        }

        console.note(
            "To go back",
            format!(
                "mv {previous} {binary}, then restart the daemon. v{target}'s migrations stay: its release notes say whether v{current} still runs on them.",
                previous = previous.display(),
                binary = binary.display(),
            ),
        );

        Ok(())
    }
}

/// Show what the update installs and what it does, before asking.
fn describe(console: &mut Console, release: &Release, current: Version, target: Version) {
    console.note(
        format!("Wident Polaris v{current} → v{target}"),
        match release.published_on() {
            Some(day) => format!("Released on {day}. Read it in full: {}", release.html_url),
            None => format!("Read it in full: {}", release.html_url),
        },
    );

    if let Some(notes) = release.body.as_deref().filter(|notes| !notes.trim().is_empty()) {
        for line in notes.trim().lines() {
            console.line(format!("  {line}"));
        }
        console.line("");
    }

    if current.is_breaking_to(&target) {
        console.warn(format!(
            "v{target} is a new minor version: it may change polaris.toml or what the connectors send. \
             Read the release notes, and update every application's connector to {}.{} as well.",
            target.major, target.minor
        ));
    }

    console.line("The update:");
    for step in [
        "downloads the release's build for this server and checks it against its SHA256SUMS;",
        "puts it in place of this binary, keeping this one as wident-polaris.old;",
        "runs its migrations on Polaris's database; if they fail, puts this version back;",
        "restarts `serve`: each worker finishes the job it is on, applications keep queueing, and the dashboard is gone for a few seconds.",
    ] {
        console.line(format!("  - {step}"));
    }
    console.line("");
}

/// Unpack the release archive into `staging` and return the binary in it.
fn unpack(staging: &Path, name: &str, bytes: &[u8]) -> laravel::Result<PathBuf> {
    let _ = std::fs::remove_dir_all(staging);
    std::fs::create_dir_all(staging)?;
    let archive = staging.join(name);
    std::fs::write(&archive, bytes)?;

    let unpacked = Command::new("tar")
        .arg("--no-same-owner")
        .arg("-xzf")
        .arg(&archive)
        .arg("-C")
        .arg(staging)
        .status()?;
    if !unpacked.success() {
        return Err(laravel::Error::msg(format!("{name} could not be unpacked.")));
    }

    let folder = name.trim_end_matches(".tar.gz");
    let binary = staging.join(folder).join("wident-polaris");
    if !binary.is_file() {
        return Err(laravel::Error::msg(format!("{name} has no wident-polaris in it.")));
    }
    Ok(binary)
}

/// The processes serving Polaris from this binary, found before it is replaced: afterwards their
/// executable is the kept copy, not this path.
fn serving(binary: &Path) -> Vec<i32> {
    let me = std::process::id();
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };

    entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().to_str()?.parse::<i32>().ok())
        .filter(|pid| *pid as u32 != me)
        .filter(|pid| {
            std::fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|exe| exe == binary)
                && std::fs::read(format!("/proc/{pid}/cmdline"))
                    .is_ok_and(|cmdline| cmdline.split(|byte| *byte == 0).any(|argument| argument == b"serve"))
        })
        .collect()
}
