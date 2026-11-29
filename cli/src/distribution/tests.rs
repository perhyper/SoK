use super::*;
use std::os::unix::fs::PermissionsExt;

fn fixture(version: &str, revision: char) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("bin")).unwrap();
    fs::write(
        root.path().join("SKILL.md"),
        format!("Synthetic skill {revision}\n"),
    )
    .unwrap();
    fs::write(
        root.path().join("bin/sok"),
        format!("#!/bin/sh\nprintf 'sok {version} (rust)\\n'\n"),
    )
    .unwrap();
    fs::set_permissions(
        root.path().join("bin/sok"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let bundle = Bundle {
        schema_version: "sok-bundle/v1".into(),
        version: version.into(),
        commit: revision.to_string().repeat(40),
        target: target(),
        repository: "example/synthetic-skill".into(),
        files: inventory(root.path()).unwrap(),
    };
    write_json(&root.path().join(MANIFEST), &bundle).unwrap();
    root
}

fn installed(root: &Path, channel: &str) -> tempfile::TempDir {
    let parent = tempfile::tempdir().unwrap();
    install(root, &parent.path().join("skill"), channel, "v1.0.0", false).unwrap();
    parent
}

fn archive(root: &Path) -> Vec<u8> {
    let mut builder = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::default()));
    builder
        .append_dir_all("structure-of-knowledge", root)
        .unwrap();
    builder.into_inner().unwrap().finish().unwrap()
}

// Fake transport exercises the production update path without GitHub access.
fn release(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let bundle = verify(root).unwrap();
    let tag = format!("v{}", bundle.version);
    let name = format!("sok-{tag}-{}.tar.gz", bundle.target);
    let bytes = archive(root);
    let metadata = serde_json::to_vec(&ReleaseManifest {
        schema_version: "sok-release/v1".into(),
        archive_sha256: digest(&bytes),
        bundle,
    })
    .unwrap();
    BTreeMap::from([
        ("release".into(), serde_json::to_vec(&serde_json::json!({
            "tag_name": tag, "draft": false, "prerelease": false,
            "assets": [
                {"name": name, "browser_download_url": "https://example.invalid/archive"},
                {"name": format!("{name}.manifest.json"), "browser_download_url": "https://example.invalid/manifest"}
            ]
        })).unwrap()),
        ("manifest".into(), metadata), ("archive".into(), bytes),
    ])
}

fn perform(
    dest: &Path,
    options: &[&str],
    remote: &BTreeMap<String, Vec<u8>>,
    calls: &mut Vec<String>,
) -> Result<i32> {
    let f = flags(
        &options.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        &["check", "force"],
    )?;
    update_at(dest, &f, |url, _limit| {
        let key = if url.starts_with("https://api.github.com/") {
            "release"
        } else {
            url.rsplit('/').next().unwrap()
        };
        calls.push(key.to_string());
        remote.get(key).cloned().context("unexpected download")
    })
}

#[test]
fn check_reads_only_metadata_and_leaves_installation_unchanged() {
    let old = fixture("1.0.0", 'a');
    let new = fixture("1.1.0", 'b');
    let home = installed(old.path(), "stable");
    let dest = home.path().join("skill");
    let receipt = fs::read(dest.join(RECEIPT)).unwrap();
    let mut calls = vec![];
    perform(&dest, &["--check"], &release(new.path()), &mut calls).unwrap();
    assert_eq!(calls, ["release", "manifest"]);
    assert_eq!(fs::read(dest.join(RECEIPT)).unwrap(), receipt);
    assert_eq!(verify(&dest).unwrap(), verify(old.path()).unwrap());
    assert!(!home
        .path()
        .join(".structure-of-knowledge.previous")
        .exists());
}

#[test]
fn same_version_new_commit_updates_both_skill_and_cli_and_keeps_backup() {
    let old = fixture("1.0.0", 'a');
    let new = fixture("1.0.0", 'b');
    let home = installed(old.path(), "stable");
    let dest = home.path().join("skill");
    perform(&dest, &[], &release(new.path()), &mut vec![]).unwrap();
    assert_eq!(verify(&dest).unwrap(), verify(new.path()).unwrap());
    assert_eq!(
        existing_receipt(&dest).unwrap().bundle,
        verify(new.path()).unwrap()
    );
    assert_eq!(
        verify(&home.path().join(".structure-of-knowledge.previous")).unwrap(),
        verify(old.path()).unwrap()
    );
    let mut calls = vec![];
    perform(&dest, &[], &release(new.path()), &mut calls).unwrap();
    assert_eq!(calls, ["release", "manifest"]);
}

#[test]
fn content_hash_changes_are_detected_even_with_the_same_commit() {
    let old = fixture("1.0.0", 'a');
    let new = fixture("1.0.0", 'a');
    fs::write(new.path().join("SKILL.md"), "Synthetic content revision\n").unwrap();
    let mut manifest: Bundle = read_json(&new.path().join(MANIFEST)).unwrap();
    manifest.files = inventory(new.path()).unwrap();
    write_json(&new.path().join(MANIFEST), &manifest).unwrap();
    let home = installed(old.path(), "stable");
    let dest = home.path().join("skill");
    perform(&dest, &[], &release(new.path()), &mut vec![]).unwrap();
    assert_eq!(verify(&dest).unwrap(), manifest);
}

#[test]
fn edited_install_needs_force_and_check_does_not_overwrite_edits() {
    let old = fixture("1.0.0", 'a');
    let new = fixture("1.1.0", 'b');
    let home = installed(old.path(), "stable");
    let dest = home.path().join("skill");
    fs::write(dest.join("SKILL.md"), "local edits").unwrap();
    let mut calls = vec![];
    assert!(perform(&dest, &[], &release(new.path()), &mut calls).is_err());
    assert!(calls.is_empty());
    perform(&dest, &["--check"], &release(new.path()), &mut calls).unwrap();
    assert_eq!(
        fs::read_to_string(dest.join("SKILL.md")).unwrap(),
        "local edits"
    );
    perform(&dest, &["--force"], &release(new.path()), &mut vec![]).unwrap();
    assert_eq!(verify(&dest).unwrap(), verify(new.path()).unwrap());
    assert_eq!(
        fs::read_to_string(
            home.path()
                .join(".structure-of-knowledge.previous/SKILL.md")
        )
        .unwrap(),
        "local edits"
    );
}

#[test]
fn pinned_and_source_installs_do_not_contact_latest_and_can_migrate_explicitly() {
    let old = fixture("1.0.0", 'a');
    let new = fixture("1.1.0", 'b');
    for channel in ["pinned", "source"] {
        let home = installed(old.path(), channel);
        let dest = home.path().join("skill");
        perform(&dest, &["--check"], &BTreeMap::new(), &mut vec![]).unwrap();
        perform(&dest, &[], &BTreeMap::new(), &mut vec![]).unwrap();
        assert_eq!(verify(&dest).unwrap(), verify(old.path()).unwrap());
        perform(
            &dest,
            &["--release", "v1.1.0"],
            &release(new.path()),
            &mut vec![],
        )
        .unwrap();
        assert_eq!(existing_receipt(&dest).unwrap().channel, "pinned");
        assert_eq!(verify(&dest).unwrap(), verify(new.path()).unwrap());
    }
}

#[test]
fn explicitly_selecting_current_release_pins_it() {
    let old = fixture("1.0.0", 'a');
    let home = installed(old.path(), "stable");
    let dest = home.path().join("skill");
    perform(
        &dest,
        &["--release", "v1.0.0"],
        &release(old.path()),
        &mut vec![],
    )
    .unwrap();
    assert_eq!(existing_receipt(&dest).unwrap().channel, "pinned");
}

#[test]
fn invalid_downloads_leave_old_installation_intact() {
    let old = fixture("1.0.0", 'a');
    let new = fixture("1.1.0", 'b');
    let good = release(new.path());
    for problem in [
        "checksum",
        "version",
        "platform",
        "repository",
        "archive_manifest",
        "missing_asset",
        "duplicate_asset",
        "draft",
        "prerelease",
        "tag",
    ] {
        let home = installed(old.path(), "stable");
        let dest = home.path().join("skill");
        let mut remote = good.clone();
        let mut meta: serde_json::Value = serde_json::from_slice(&remote["manifest"]).unwrap();
        let mut info: serde_json::Value = serde_json::from_slice(&remote["release"]).unwrap();
        match problem {
            "checksum" => {
                remote.insert("archive".into(), b"damaged download".to_vec());
            }
            "version" => meta["bundle"]["version"] = "9.0.0".into(),
            "platform" => meta["bundle"]["target"] = "wrong-target".into(),
            "repository" => meta["bundle"]["repository"] = "wrong/repository".into(),
            "archive_manifest" => meta["bundle"]["commit"] = "c".repeat(40).into(),
            "missing_asset" => info["assets"] = serde_json::json!([]),
            "duplicate_asset" => {
                let duplicate = info["assets"][1].clone();
                info["assets"].as_array_mut().unwrap().push(duplicate);
            }
            "draft" => info["draft"] = true.into(),
            "prerelease" => info["prerelease"] = true.into(),
            "tag" => info["tag_name"] = "main".into(),
            _ => unreachable!(),
        }
        remote.insert("manifest".into(), serde_json::to_vec(&meta).unwrap());
        remote.insert("release".into(), serde_json::to_vec(&info).unwrap());
        assert!(
            perform(&dest, &[], &remote, &mut vec![]).is_err(),
            "{problem}"
        );
        assert_eq!(
            verify(&dest).unwrap(),
            verify(old.path()).unwrap(),
            "{problem}"
        );
        assert!(!home
            .path()
            .join(".structure-of-knowledge.previous")
            .exists());
    }
}

#[test]
fn no_implicit_downgrades_but_an_explicit_release_allows_them() {
    let old = fixture("2.0.0", 'a');
    let new = fixture("1.0.0", 'b');
    let home = installed(old.path(), "stable");
    let dest = home.path().join("skill");
    let mut calls = vec![];
    perform(&dest, &[], &release(new.path()), &mut calls).unwrap();
    assert_eq!(calls, ["release"]);
    assert_eq!(verify(&dest).unwrap(), verify(old.path()).unwrap());
    perform(
        &dest,
        &["--release", "v1.0.0"],
        &release(new.path()),
        &mut vec![],
    )
    .unwrap();
    assert_eq!(verify(&dest).unwrap(), verify(new.path()).unwrap());
}

#[test]
fn invalid_staged_binary_never_replaces_existing_installation() {
    let old = fixture("1.0.0", 'a');
    let new = fixture("1.1.0", 'b');
    fs::write(new.path().join("bin/sok"), "#!/bin/sh\nexit 1\n").unwrap();
    let mut bundle: Bundle = read_json(&new.path().join(MANIFEST)).unwrap();
    bundle.files = inventory(new.path()).unwrap();
    write_json(&new.path().join(MANIFEST), &bundle).unwrap();
    let home = installed(old.path(), "stable");
    let dest = home.path().join("skill");
    assert!(perform(&dest, &[], &release(new.path()), &mut vec![]).is_err());
    assert_eq!(verify(&dest).unwrap(), verify(old.path()).unwrap());
}

#[test]
fn bundle_verification_rejects_extra_missing_edited_and_symlinked_files() {
    for problem in ["extra", "missing", "edited", "symlink", "manifest"] {
        let root = fixture("1.0.0", 'a');
        match problem {
            "extra" => fs::write(root.path().join("private-notes.md"), "synthetic").unwrap(),
            "missing" => fs::remove_file(root.path().join("SKILL.md")).unwrap(),
            "edited" => fs::write(root.path().join("SKILL.md"), "edited").unwrap(),
            "symlink" => std::os::unix::fs::symlink("SKILL.md", root.path().join("link")).unwrap(),
            "manifest" => {
                let mut bundle: Bundle = read_json(&root.path().join(MANIFEST)).unwrap();
                bundle.files.insert("../escape".into(), "a".repeat(64));
                write_json(&root.path().join(MANIFEST), &bundle).unwrap();
            }
            _ => unreachable!(),
        }
        assert!(verify(root.path()).is_err(), "{problem}");
    }
}

#[test]
fn extraction_rejects_traversal_links_duplicates_and_oversized_entries() {
    for (path, kind, count, size) in [
        ("../escape", tar::EntryType::Regular, 1, 0),
        ("/absolute", tar::EntryType::Regular, 1, 0),
        ("other-root/file", tar::EntryType::Regular, 1, 0),
        ("structure-of-knowledge/link", tar::EntryType::Symlink, 1, 0),
        ("structure-of-knowledge/link", tar::EntryType::Link, 1, 0),
        ("structure-of-knowledge/file", tar::EntryType::Regular, 2, 0),
        (
            "structure-of-knowledge/file",
            tar::EntryType::Regular,
            1,
            LIMIT + 1,
        ),
    ] {
        let mut builder = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::default()));
        for _ in 0..count {
            let mut header = tar::Header::new_gnu();
            // Write raw path bytes to construct malicious input that tar's builder normally rejects.
            header.as_mut_bytes()[..path.len()].copy_from_slice(path.as_bytes());
            header.set_entry_type(kind);
            header.set_mode(0o644);
            header.set_size(size);
            header.set_cksum();
            builder.append(&header, std::io::empty()).unwrap();
        }
        let bytes = builder.into_inner().unwrap().finish().unwrap();
        let dest = tempfile::tempdir().unwrap();
        assert!(unpack(&bytes, dest.path()).is_err(), "{path}");
    }
}

#[test]
fn migration_requires_force_and_concurrent_updates_are_locked() {
    let bundle = fixture("1.0.0", 'a');
    let home = tempfile::tempdir().unwrap();
    let dest = home.path().join("skill");
    fs::create_dir(&dest).unwrap();
    fs::write(dest.join("SKILL.md"), "legacy install").unwrap();
    assert!(install(bundle.path(), &dest, "stable", "v1.0.0", false).is_err());
    install(bundle.path(), &dest, "stable", "v1.0.0", true).unwrap();
    let _lock = lock_install(&dest).unwrap();
    assert!(lock_install(&dest).is_err());
}
