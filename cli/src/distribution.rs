//! Complete skill + native CLI bundles and explicit, revision-aware updates.
use anyhow::{bail, Context, Result};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use fs2::FileExt;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const MANIFEST: &str = "sok-bundle.json";
const RECEIPT: &str = ".sok-install.json";
const LIMIT: u64 = 128 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Bundle {
    schema_version: String,
    version: String,
    commit: String,
    target: String,
    repository: String,
    files: BTreeMap<String, String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    schema_version: String,
    channel: String,
    source_ref: String,
    installed_at: String,
    bundle: Bundle,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReleaseManifest {
    schema_version: String,
    archive_sha256: String,
    bundle: Bundle,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

pub(crate) fn print_update_usage() {
    println!("Usage: sok update [--check] [--release TAG] [--force]\n\nChecks or updates the installation containing this executable. Default: latest stable\nGitHub release. --check never changes installed files. --release selects and pins\na release (also opts source installs into release distribution). --force explicitly\nallows replacing local edits. Source and pinned installs require --release to change.\nA previous installation is retained in the sibling .structure-of-knowledge.previous directory.");
}
pub(crate) fn print_distribution_usage() {
    println!("Release/installer helpers:\n  sok distribution package --root DIR --binary FILE --output FILE --commit SHA [--repository OWNER/REPO]\n  sok distribution install --bundle-dir DIR [--install-dir DIR] [--release TAG]\n  sok distribution record --install-dir DIR --commit SHA --source-ref REF [--repository OWNER/REPO]\n  sok distribution verify --bundle-dir DIR");
}

fn flags(args: &[String], bools: &[&str]) -> Result<BTreeMap<String, String>> {
    let mut flags = BTreeMap::new();
    let mut i = 0;
    while i < args.len() {
        let key = args[i].strip_prefix("--").context("expected --option")?;
        let value = if bools.contains(&key) {
            "true".to_string()
        } else {
            i += 1;
            args.get(i).context("missing option value")?.clone()
        };
        if flags.insert(key.to_string(), value).is_some() {
            bail!("duplicate option --{key}");
        }
        i += 1;
    }
    Ok(flags)
}
fn required<'a>(f: &'a BTreeMap<String, String>, name: &str) -> Result<&'a str> {
    f.get(name)
        .map(String::as_str)
        .with_context(|| format!("missing --{name}"))
}
fn allowed(f: &BTreeMap<String, String>, names: &[&str]) -> Result<()> {
    for name in f.keys() {
        if !names.contains(&name.as_str()) {
            bail!("unknown option --{name}");
        }
    }
    Ok(())
}
fn target() -> String {
    env!("SOK_TARGET").to_string()
}
fn safe_path(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && Path::new(path)
            .components()
            .all(|p| matches!(p, Component::Normal(_)))
}
fn valid_repository(repo: &str) -> bool {
    let parts: Vec<_> = repo.split('/').collect();
    parts.len() == 2
        && parts.iter().all(|s| {
            !s.is_empty()
                && *s != "."
                && *s != ".."
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        })
}
fn digest(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}
fn file_hash(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    std::io::copy(&mut file, &mut hash)?;
    Ok(hex::encode(hash.finalize()))
}
fn inventory(root: &Path) -> Result<BTreeMap<String, String>> {
    fn visit(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) -> Result<()> {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            let relative = path
                .strip_prefix(root)?
                .to_str()
                .context("non-UTF8 package path")?
                .to_string();
            let meta = fs::symlink_metadata(&path)?;
            if meta.is_dir() {
                visit(root, &path, out)?;
            } else if !meta.is_file() {
                bail!("links and special files are not allowed: {relative}");
            } else if relative != MANIFEST && relative != RECEIPT {
                out.insert(relative, file_hash(&path)?);
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    visit(root, root, &mut out)?;
    Ok(out)
}
fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    Ok(serde_json::from_slice(
        &fs::read(path).with_context(|| format!("read {}", path.display()))?,
    )?)
}
fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    fs::write(path, serde_json::to_vec_pretty(value)?)?;
    Ok(())
}
fn validate_manifest(bundle: &Bundle) -> Result<()> {
    if bundle.schema_version != "sok-bundle/v1" || !valid_repository(&bundle.repository) {
        bail!("unsupported or invalid bundle manifest");
    }
    semver::Version::parse(&bundle.version).context("invalid bundle version")?;
    if bundle.commit.len() != 40 || !bundle.commit.bytes().all(|b| b.is_ascii_hexdigit()) {
        bail!("bundle needs an exact 40-character Git commit");
    }
    if bundle.target != target() {
        bail!("bundle platform does not match this executable");
    }
    for (path, hash) in &bundle.files {
        if !safe_path(path)
            || path == MANIFEST
            || path == RECEIPT
            || hash.len() != 64
            || !hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            bail!("invalid file hash entry: {path}");
        }
        if !(path == "SKILL.md"
            || path == "LICENSE"
            || path == "bin/sok"
            || path.starts_with("references/")
            || path.starts_with("assets/")
            || path.starts_with("scripts/")
            || path.starts_with("agents/"))
        {
            bail!("unexpected bundle file: {path}");
        }
    }
    for path in ["SKILL.md", "bin/sok"] {
        if !bundle.files.contains_key(path) {
            bail!("bundle is missing {path}");
        }
    }
    Ok(())
}
fn verify(root: &Path) -> Result<Bundle> {
    let bundle: Bundle = read_json(&root.join(MANIFEST))?;
    validate_manifest(&bundle)?;
    if inventory(root)? != bundle.files {
        bail!("bundle files do not match their recorded hashes");
    }
    Ok(bundle)
}
fn check_binary(root: &Path, version: &str) -> Result<()> {
    let output = Command::new(root.join("bin/sok"))
        .arg("--version")
        .output()
        .context("execute staged CLI")?;
    if !output.status.success()
        || String::from_utf8_lossy(&output.stdout).trim() != format!("sok {version} (rust)")
    {
        bail!("staged CLI version does not match the bundle");
    }
    Ok(())
}
fn default_install_dir() -> Result<PathBuf> {
    let home = match std::env::var_os("CODEX_HOME") {
        Some(home) => PathBuf::from(home),
        None => PathBuf::from(std::env::var_os("HOME").context("HOME or CODEX_HOME is required")?)
            .join(".codex"),
    };
    Ok(home.join("skills/structure-of-knowledge"))
}
fn lock_install(dest: &Path) -> Result<File> {
    let parent = dest.parent().context("install directory needs a parent")?;
    fs::create_dir_all(parent)?;
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(parent.join(".structure-of-knowledge.update.lock"))?;
    file.try_lock_exclusive()
        .context("another SoK installation or update is running")?;
    Ok(file)
}
fn existing_receipt(dest: &Path) -> Result<Receipt> {
    let receipt: Receipt = read_json(&dest.join(RECEIPT))
        .context("installation has no supported receipt; rerun the current installer once")?;
    if receipt.schema_version != "sok-install/v1"
        || !["stable", "pinned", "source"].contains(&receipt.channel.as_str())
    {
        bail!("unsupported installation receipt");
    }
    validate_manifest(&receipt.bundle)?;
    Ok(receipt)
}
fn modified(dest: &Path, receipt: &Receipt) -> Result<bool> {
    Ok(inventory(dest)? != receipt.bundle.files
        || read_json::<Bundle>(&dest.join(MANIFEST))
            .map_or(true, |bundle| bundle != receipt.bundle))
}

// Caller holds the sibling lock through checking, staging and replacement.
fn install(root: &Path, dest: &Path, channel: &str, source_ref: &str, force: bool) -> Result<()> {
    if fs::symlink_metadata(dest).is_ok_and(|m| m.file_type().is_symlink()) {
        bail!("refusing to replace a symlink installation");
    }
    let bundle = verify(root)?;
    if dest.exists() && !force {
        let receipt = existing_receipt(dest)?;
        if modified(dest, &receipt)? {
            bail!("installation has local changes; back them up or explicitly use --force");
        }
    }
    let parent = dest.parent().context("missing installation parent")?;
    let stage = tempfile::Builder::new()
        .prefix(".sok-stage-")
        .tempdir_in(parent)?;
    for path in bundle.files.keys() {
        let to = stage.path().join(path);
        fs::create_dir_all(to.parent().context("missing file parent")?)?;
        fs::copy(root.join(path), to)?;
    }
    write_json(&stage.path().join(MANIFEST), &bundle)?;
    verify(stage.path())?;
    check_binary(stage.path(), &bundle.version)?;
    write_json(
        &stage.path().join(RECEIPT),
        &Receipt {
            schema_version: "sok-install/v1".into(),
            channel: channel.into(),
            source_ref: source_ref.into(),
            installed_at: chrono::Utc::now().to_rfc3339(),
            bundle,
        },
    )?;
    let backup = parent.join(".structure-of-knowledge.previous");
    if backup.exists() {
        fs::remove_dir_all(&backup)?;
    }
    if dest.exists() {
        fs::rename(dest, &backup)?;
    }
    if let Err(error) = fs::rename(stage.path(), dest) {
        if backup.exists() {
            fs::rename(&backup, dest).context("restore previous installation")?;
        }
        return Err(error.into());
    }
    println!("Installed SoK at {}", dest.display());
    Ok(())
}

pub(crate) fn run(args: &[String]) -> Result<i32> {
    let command = args.first().context("missing distribution subcommand")?;
    let f = flags(&args[1..], &["force"])?;
    match command.as_str() {
        "bootstrap" => {
            allowed(
                &f,
                &[
                    "archive",
                    "expected-release",
                    "install-dir",
                    "release",
                    "source-ref",
                    "force",
                ],
            )?;
            let path = Path::new(required(&f, "archive")?);
            if fs::metadata(path)?.len() > 64 * 1024 * 1024 {
                bail!("archive exceeds download size limit");
            }
            let temp = tempfile::tempdir()?;
            let root = unpack(&fs::read(path)?, temp.path())?;
            let bundle = verify(&root)?;
            if let Some(tag) = f.get("expected-release") {
                if tag != &format!("v{}", bundle.version) {
                    bail!("downloaded release and bundle version differ");
                }
            }
            let mut next = vec![
                "install".to_string(),
                "--bundle-dir".into(),
                root.to_string_lossy().into_owned(),
            ];
            for (k, v) in &f {
                if !["archive", "expected-release"].contains(&k.as_str()) {
                    next.push(format!("--{k}"));
                    if k != "force" {
                        next.push(v.clone());
                    }
                }
            }
            return run(&next);
        }
        "package" => {
            allowed(&f, &["root", "binary", "output", "commit", "repository"])?;
            package(
                Path::new(required(&f, "root")?),
                Path::new(required(&f, "binary")?),
                Path::new(required(&f, "output")?),
                required(&f, "commit")?,
                f.get("repository")
                    .map(String::as_str)
                    .unwrap_or("perhyper/SoK"),
            )?;
        }
        "verify" => {
            allowed(&f, &["bundle-dir"])?;
            verify(Path::new(required(&f, "bundle-dir")?))?;
        }
        "install" => {
            allowed(
                &f,
                &[
                    "bundle-dir",
                    "install-dir",
                    "release",
                    "source-ref",
                    "force",
                ],
            )?;
            let dest = f
                .get("install-dir")
                .map(PathBuf::from)
                .map(Ok)
                .unwrap_or_else(default_install_dir)?;
            let _lock = lock_install(&dest)?;
            let root = Path::new(required(&f, "bundle-dir")?);
            let bundle = verify(root)?;
            let tag = f
                .get("release")
                .cloned()
                .unwrap_or_else(|| format!("v{}", bundle.version));
            if tag != format!("v{}", bundle.version) {
                bail!("release tag and bundle version differ");
            }
            if f.contains_key("release") && f.contains_key("source-ref") {
                bail!("choose either --release or --source-ref");
            }
            let channel = if f.contains_key("source-ref") {
                "source"
            } else if f.contains_key("release") {
                "pinned"
            } else {
                "stable"
            };
            install(
                root,
                &dest,
                channel,
                f.get("source-ref").unwrap_or(&tag),
                f.contains_key("force"),
            )?;
        }
        "record" => {
            allowed(&f, &["install-dir", "commit", "source-ref", "repository"])?;
            let dest = Path::new(required(&f, "install-dir")?);
            let bundle = Bundle {
                schema_version: "sok-bundle/v1".into(),
                version: env!("CARGO_PKG_VERSION").into(),
                commit: required(&f, "commit")?.into(),
                target: target(),
                repository: f
                    .get("repository")
                    .cloned()
                    .unwrap_or("perhyper/SoK".into()),
                files: inventory(dest)?,
            };
            validate_manifest(&bundle)?;
            check_binary(dest, &bundle.version)?;
            write_json(&dest.join(MANIFEST), &bundle)?;
            write_json(
                &dest.join(RECEIPT),
                &Receipt {
                    schema_version: "sok-install/v1".into(),
                    channel: "source".into(),
                    source_ref: required(&f, "source-ref")?.into(),
                    installed_at: chrono::Utc::now().to_rfc3339(),
                    bundle,
                },
            )?;
        }
        _ => bail!("unknown distribution command: {command}"),
    }
    Ok(0)
}

fn package(
    root: &Path,
    binary: &Path,
    output: &Path,
    commit: &str,
    repository: &str,
) -> Result<()> {
    // Only tracked portable skill files enter a release; ignored local research never does.
    let listing = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z", "--", "structure-of-knowledge/"])
        .output()?;
    if !listing.status.success() {
        bail!("packaging requires a Git checkout");
    }
    let stage = tempfile::tempdir()?;
    for name in listing.stdout.split(|b| *b == 0).filter(|b| !b.is_empty()) {
        let name = std::str::from_utf8(name)?;
        let relative = name
            .strip_prefix("structure-of-knowledge/")
            .context("unexpected tracked path")?;
        if !safe_path(relative) || !fs::symlink_metadata(root.join(name))?.is_file() {
            bail!("invalid package path {name}");
        }
        let to = stage.path().join(relative);
        fs::create_dir_all(to.parent().context("missing parent")?)?;
        fs::copy(root.join(name), to)?;
    }
    fs::copy(root.join("LICENSE"), stage.path().join("LICENSE"))?;
    fs::create_dir_all(stage.path().join("bin"))?;
    fs::copy(binary, stage.path().join("bin/sok"))?;
    let bundle = Bundle {
        schema_version: "sok-bundle/v1".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        commit: commit.into(),
        target: target(),
        repository: repository.into(),
        files: inventory(stage.path())?,
    };
    validate_manifest(&bundle)?;
    check_binary(stage.path(), &bundle.version)?;
    write_json(&stage.path().join(MANIFEST), &bundle)?;
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut archive = tar::Builder::new(GzEncoder::new(
        File::create(output)?,
        Compression::default(),
    ));
    archive.append_dir_all("structure-of-knowledge", stage.path())?;
    archive.into_inner()?.finish()?;
    let name = output
        .file_name()
        .context("archive filename missing")?
        .to_string_lossy();
    fs::write(
        output.with_file_name(format!("{name}.sha256")),
        format!("{}  {name}\n", file_hash(output)?),
    )?;
    write_json(
        &output.with_file_name(format!("{name}.manifest.json")),
        &ReleaseManifest {
            schema_version: "sok-release/v1".into(),
            archive_sha256: file_hash(output)?,
            bundle: bundle.clone(),
        },
    )?;
    println!("Packaged {} ({})", output.display(), bundle.target);
    Ok(())
}

fn unpack(bytes: &[u8], dest: &Path) -> Result<PathBuf> {
    let mut archive = tar::Archive::new(GzDecoder::new(bytes));
    let mut seen = std::collections::BTreeSet::new();
    let mut size = 0u64;
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let name = path.to_str().context("invalid archive path")?;
        if !safe_path(name)
            || !path.starts_with("structure-of-knowledge")
            || !seen.insert(path.clone())
        {
            bail!("unsafe or duplicate archive entry");
        }
        let kind = entry.header().entry_type();
        if !(kind.is_dir() || kind.is_file()) {
            bail!("archive links and special files are not allowed");
        }
        size = size
            .checked_add(entry.size())
            .context("archive size overflow")?;
        if size > LIMIT || seen.len() > 4096 {
            bail!("archive exceeds extraction limits");
        }
        if !entry.unpack_in(dest)? {
            bail!("archive path escaped extraction directory");
        }
    }
    Ok(dest.join("structure-of-knowledge"))
}
fn download(client: &Client, url: &str, limit: u64) -> Result<Vec<u8>> {
    if !url.starts_with("https://") {
        bail!("updates require HTTPS");
    }
    let response = client.get(url).send()?.error_for_status()?;
    let mut bytes = Vec::new();
    response.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        bail!("download exceeds size limit");
    }
    Ok(bytes)
}
fn release_version(tag: &str) -> Result<semver::Version> {
    let version = semver::Version::parse(tag.strip_prefix('v').unwrap_or(tag))?;
    if tag != format!("v{version}") {
        bail!("release tags must use vMAJOR.MINOR.PATCH");
    }
    Ok(version)
}

pub(crate) fn update(args: &[String]) -> Result<i32> {
    let f = flags(args, &["check", "force"])?;
    allowed(&f, &["check", "force", "release"])?;
    let executable = std::env::current_exe()?.canonicalize()?;
    let dest = executable
        .parent()
        .and_then(Path::parent)
        .context("could not locate installed skill")?;
    if executable.parent().and_then(Path::file_name) != Some(std::ffi::OsStr::new("bin")) {
        bail!("run update from the installed skill's bin/sok, not a build directory");
    }
    let client = Client::builder()
        .user_agent(crate::cli::version_string())
        .timeout(Duration::from_secs(60))
        .connect_timeout(Duration::from_secs(10))
        .https_only(true)
        .build()?;
    update_at(dest, &f, |url, limit| download(&client, url, limit))
}

fn update_at(
    dest: &Path,
    f: &BTreeMap<String, String>,
    mut fetch: impl FnMut(&str, u64) -> Result<Vec<u8>>,
) -> Result<i32> {
    let _lock = lock_install(dest)?;
    let receipt = existing_receipt(dest)?;
    let local_changes = modified(dest, &receipt)?;
    println!(
        "Installed: {} ({}, {}, ref {})",
        receipt.bundle.version, receipt.bundle.commit, receipt.channel, receipt.source_ref
    );
    if local_changes {
        println!("Local changes detected.");
    }
    if receipt.channel != "stable" && !f.contains_key("release") {
        println!(
            "This installation is {}. Use --release vX.Y.Z to select a release explicitly.",
            receipt.channel
        );
        return Ok(0);
    }
    if local_changes && !f.contains_key("check") && !f.contains_key("force") {
        bail!("refusing to replace local changes; back them up or explicitly use --force");
    }
    let requested = f.get("release");
    if let Some(tag) = requested {
        release_version(tag)?;
    }
    let endpoint = requested
        .map(|tag| format!("tags/{tag}"))
        .unwrap_or("latest".into());
    let release: Release = serde_json::from_slice(&fetch(
        &format!(
            "https://api.github.com/repos/{}/releases/{endpoint}",
            receipt.bundle.repository
        ),
        4 * 1024 * 1024,
    )?)?;
    let available = release_version(&release.tag_name)?;
    if release.draft || ((release.prerelease || !available.pre.is_empty()) && requested.is_none()) {
        bail!("not a stable published release");
    }
    if requested.is_some_and(|tag| tag != &release.tag_name) {
        bail!("release response does not match requested tag");
    }
    if requested.is_none() && available < semver::Version::parse(&receipt.bundle.version)? {
        println!(
            "Installed version is newer than the latest stable release; leaving it unchanged."
        );
        return Ok(0);
    }
    let filename = format!("sok-{}-{}.tar.gz", release.tag_name, receipt.bundle.target);
    let asset = |name: &str| -> Result<&str> {
        let matches: Vec<_> = release.assets.iter().filter(|a| a.name == name).collect();
        if matches.len() != 1 {
            bail!(
                "release {} has no unique {name} asset; no files changed",
                release.tag_name
            );
        }
        Ok(&matches[0].browser_download_url)
    };
    let archive_url = asset(&filename)?;
    let manifest: ReleaseManifest = serde_json::from_slice(&fetch(
        asset(&format!("{filename}.manifest.json"))?,
        4 * 1024 * 1024,
    )?)?;
    if manifest.schema_version != "sok-release/v1"
        || manifest.archive_sha256.len() != 64
        || !manifest
            .archive_sha256
            .bytes()
            .all(|b| b.is_ascii_hexdigit())
    {
        bail!("unsupported release manifest");
    }
    let bundle = &manifest.bundle;
    validate_manifest(bundle)?;
    if bundle.repository != receipt.bundle.repository || bundle.version != available.to_string() {
        bail!("release identity does not match bundle metadata");
    }
    if bundle == &receipt.bundle
        && !local_changes
        && (requested.is_none() || receipt.channel == "pinned")
    {
        println!("Already up to date.");
        return Ok(0);
    }
    println!("Available: {} ({})", bundle.version, bundle.commit);
    if f.contains_key("check") {
        println!(
            "Update available; run sok update{} to install.",
            requested
                .map(|t| format!(" --release {t}"))
                .unwrap_or_default()
        );
        return Ok(0);
    }
    let bytes = fetch(archive_url, 64 * 1024 * 1024)?;
    if digest(&bytes) != manifest.archive_sha256 {
        bail!("release archive checksum mismatch");
    }
    let temp = tempfile::tempdir()?;
    let root = unpack(&bytes, temp.path())?;
    if &verify(&root)? != bundle {
        bail!("archive differs from release manifest");
    }
    install(
        &root,
        dest,
        if requested.is_some() {
            "pinned"
        } else {
            "stable"
        },
        &release.tag_name,
        f.contains_key("force"),
    )?;
    Ok(0)
}

#[cfg(all(test, unix))]
mod tests;
