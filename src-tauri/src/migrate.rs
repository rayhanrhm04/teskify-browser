use std::{
    fs, io,
    path::Path,
};

pub(crate) const LEGACY_IDENTIFIER: &str = "com.qara.phasezero";
pub(crate) const APP_IDENTIFIER: &str = "com.teskify.browser";
const MARKER: &str = ".migrated-from-com.qara.phasezero";

const PROFILE_RENAMES: &[(&[u8; 16], &[u8; 16])] = &[
    (b"qara-work-v1-001", b"tesk-work-v1-001"),
    (b"qara-test-p-0001", b"tesk-test-p-0001"),
    (b"qara-test-w-0001", b"tesk-test-w-0001"),
];

pub(crate) fn migrate_legacy_app_data(new_dir: &Path) -> Result<(), String> {
    let Some(parent) = new_dir.parent() else {
        return Ok(());
    };
    if new_dir.file_name().and_then(|name| name.to_str()) != Some(APP_IDENTIFIER) {
        return Ok(());
    }
    migrate_tree(&parent.join(LEGACY_IDENTIFIER), new_dir)
}

pub(crate) fn migrate_tree(old_dir: &Path, new_dir: &Path) -> Result<(), String> {
    if old_dir == new_dir || !old_dir.is_dir() {
        return Ok(());
    }
    if new_path_in_use(new_dir) {
        return Ok(());
    }
    copy_dir(old_dir, new_dir).map_err(|error| {
        format!(
            "Could not copy Teskify data from {} to {}: {error}",
            old_dir.display(),
            new_dir.display()
        )
    })?;
    rename_legacy_profiles(new_dir).map_err(|error| {
        format!(
            "Could not rename migrated WebView2 profiles in {}: {error}",
            new_dir.display()
        )
    })?;
    fs::write(new_dir.join(MARKER), LEGACY_IDENTIFIER).map_err(|error| {
        format!(
            "Could not record data migration in {}: {error}",
            new_dir.display()
        )
    })?;
    Ok(())
}

fn new_path_in_use(dir: &Path) -> bool {
    dir.join(MARKER).is_file()
        || dir.join("browser.sqlite3").is_file()
        || dir.join("work").join("browser.sqlite3").is_file()
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let source = entry.path();
        let destination = to.join(entry.file_name());
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            copy_dir(&source, &destination)?;
        } else if file_type.is_file() {
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&source, &destination)?;
        }
    }
    Ok(())
}

fn profile_hex(id: &[u8; 16]) -> String {
    id.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn rename_legacy_profiles(root: &Path) -> io::Result<()> {
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
                pending.push(path.clone());
            }
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            for (old, new) in PROFILE_RENAMES {
                if name.eq_ignore_ascii_case(&profile_hex(old)) {
                    let destination = path.with_file_name(profile_hex(new));
                    if !destination.exists() {
                        fs::rename(&path, destination)?;
                    }
                    break;
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn temp_root() -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("teskify-migrate-{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn copies_personal_and_work_libraries_without_deleting_the_legacy_folder() {
        let root = temp_root();
        let old_dir = root.join(LEGACY_IDENTIFIER);
        let new_dir = root.join(APP_IDENTIFIER);
        fs::create_dir_all(old_dir.join("work")).unwrap();
        fs::write(old_dir.join("browser.sqlite3"), b"personal").unwrap();
        fs::write(old_dir.join("work").join("browser.sqlite3"), b"work").unwrap();
        let old_profile = old_dir.join("EBWebView").join(profile_hex(b"qara-work-v1-001"));
        fs::create_dir_all(&old_profile).unwrap();
        fs::write(old_profile.join("Cookies"), b"work-cookies").unwrap();

        migrate_tree(&old_dir, &new_dir).unwrap();

        assert_eq!(fs::read(new_dir.join("browser.sqlite3")).unwrap(), b"personal");
        assert_eq!(
            fs::read(new_dir.join("work").join("browser.sqlite3")).unwrap(),
            b"work"
        );
        assert!(old_dir.join("browser.sqlite3").is_file());
        assert!(new_dir.join(MARKER).is_file());
        let new_profile = new_dir
            .join("EBWebView")
            .join(profile_hex(b"tesk-work-v1-001"));
        assert_eq!(fs::read(new_profile.join("Cookies")).unwrap(), b"work-cookies");
        assert!(!new_dir
            .join("EBWebView")
            .join(profile_hex(b"qara-work-v1-001"))
            .exists());

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn skips_copy_when_the_new_path_already_has_library_data() {
        let root = temp_root();
        let old_dir = root.join(LEGACY_IDENTIFIER);
        let new_dir = root.join(APP_IDENTIFIER);
        fs::create_dir_all(&old_dir).unwrap();
        fs::create_dir_all(&new_dir).unwrap();
        fs::write(old_dir.join("browser.sqlite3"), b"legacy").unwrap();
        fs::write(new_dir.join("browser.sqlite3"), b"current").unwrap();

        migrate_tree(&old_dir, &new_dir).unwrap();

        assert_eq!(fs::read(new_dir.join("browser.sqlite3")).unwrap(), b"current");
        assert_eq!(fs::read(old_dir.join("browser.sqlite3")).unwrap(), b"legacy");
        let _ = fs::remove_dir_all(root);
    }
}
