//! Updates a program from the GitHub releases of its repository.
//!
//! [`check`] asks GitHub for the latest release and returns it if it is
//! newer than a version; [`install_self`] and [`install_to`] download this
//! system's file from it, check it against the release's `SHA256SUMS` and
//! put it in place of the program. The releases are the ones
//! github.com/ThEeLxD192/shared-rust-workflows publishes: a file per system
//! (`<binary>-x86_64-linux`, `<binary>-x86_64-windows.exe`) and a
//! `SHA256SUMS` listing them, as `sha256sum` writes it.
//!
//! Requests are anonymous: GitHub allows 60 an hour from one address.

use std::io::Read;
use std::path::Path;
use std::time::Duration;

const CHECKSUMS: &str = "SHA256SUMS";
/// More than any program of these will ever weigh.
const MAX_SIZE: u64 = 200 << 20;

/// A release that has a file for this system.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// "1.2.3", without the tag's "v".
    pub version: String,
    /// The file's name in the release.
    pub asset: String,
    url: String,
    checksums: Option<String>,
}

/// The file a release of `binary` has for this system:
/// `<binary>-x86_64-linux` or `<binary>-x86_64-windows.exe`.
pub fn asset_name(binary: &str) -> String {
    if cfg!(windows) { format!("{binary}-x86_64-windows.exe") } else { format!("{binary}-x86_64-linux") }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .user_agent("release-updater")
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into()
}

/// "v1.2.3" or "1.2.3" → (1, 2, 3); a pre-release or build suffix is
/// ignored.
pub fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let mut parts = text.trim().trim_start_matches('v').split('.').map(|p| p.split(['-', '+']).next().unwrap_or(p).parse::<u64>());
    Some((parts.next()?.ok()?, parts.next().unwrap_or(Ok(0)).ok()?, parts.next().unwrap_or(Ok(0)).ok()?))
}

/// Whether `release` is a newer version than `current`; false if either
/// is not a version.
pub fn is_newer(release: &str, current: &str) -> bool {
    match (parse_version(release), parse_version(current)) {
        (Some(r), Some(c)) => r > c,
        _ => false,
    }
}

/// The latest release of `repo` ("owner/name") with the file `asset`.
/// None if nothing is published yet or the latest release lacks the file.
pub fn latest(repo: &str, asset: &str) -> Result<Option<Release>, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let mut response = match agent().get(&url).header("Accept", "application/vnd.github+json").call() {
        Ok(response) => response,
        // No release published yet.
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let release: serde_json::Value = response.body_mut().read_json().map_err(|e| e.to_string())?;
    let tag = release["tag_name"].as_str().unwrap_or_default();
    if parse_version(tag).is_none() {
        return Ok(None);
    }
    let find = |name: &str| {
        release["assets"]
            .as_array()?
            .iter()
            .find(|a| a["name"].as_str() == Some(name))
            .and_then(|a| a["browser_download_url"].as_str())
            .map(str::to_owned)
    };
    let Some(url) = find(asset) else { return Ok(None) };
    Ok(Some(Release { version: tag.trim_start_matches('v').to_owned(), asset: asset.to_owned(), url, checksums: find(CHECKSUMS) }))
}

/// The latest release of `repo` with the file `asset`, if newer than
/// `current`.
pub fn check(repo: &str, asset: &str, current: &str) -> Result<Option<Release>, String> {
    Ok(latest(repo, asset)?.filter(|r| is_newer(&r.version, current)))
}

fn fetch(url: &str) -> Result<Vec<u8>, String> {
    let mut response = agent().get(url).call().map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    response.body_mut().as_reader().take(MAX_SIZE).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn sha256(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// `sha256sum` output: "<hash>  <name>" lines ("*<name>" in binary mode).
fn expected_hash(list: &str, name: &str) -> Option<String> {
    list.lines().find_map(|line| {
        let (hash, file) = line.split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then(|| hash.to_lowercase())
    })
}

/// The release's file, checked against its SHA256SUMS.
pub fn download(release: &Release) -> Result<Vec<u8>, String> {
    let Some(checksums) = &release.checksums else { return Err("the release has no SHA256SUMS".into()) };
    let list = String::from_utf8(fetch(checksums)?).map_err(|e| e.to_string())?;
    let expected = expected_hash(&list, &release.asset).ok_or_else(|| format!("SHA256SUMS lists no {}", release.asset))?;
    let bytes = fetch(&release.url)?;
    if sha256(&bytes) != expected {
        return Err(format!("{} does not match its checksum", release.asset));
    }
    Ok(bytes)
}

/// Writes `bytes` beside `path` (same disk), executable, and returns where.
fn write_beside(path: &Path, bytes: &[u8]) -> Result<std::path::PathBuf, String> {
    let mut name = path.file_name().ok_or("no file name")?.to_owned();
    name.push(".new");
    let new = path.with_file_name(name);
    std::fs::write(&new, bytes).map_err(|e| format!("{}: {e}", new.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    Ok(new)
}

/// Downloads the release and puts it in place of the running program. The
/// program keeps running the old version until it starts again
/// ([`restart`]).
pub fn install_self(release: &Release) -> Result<(), String> {
    let bytes = download(release)?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let new = write_beside(&exe, &bytes)?;
    let result = self_replace::self_replace(&new).map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&new);
    result
}

/// Downloads the release and puts it in place of the program at `path`
/// (another program, which may be running: on Linux it keeps the old file
/// until it starts again). Not for a running program on Windows: use
/// [`install_self`] from it.
pub fn install_to(release: &Release, path: &Path) -> Result<(), String> {
    let bytes = download(release)?;
    let new = write_beside(path, &bytes)?;
    std::fs::rename(&new, path).map_err(|e| {
        let _ = std::fs::remove_file(&new);
        format!("{}: {e}", path.display())
    })
}

/// Starts the program again (the new version once installed), with the
/// same arguments. `exe` is where it was started from: after the swap,
/// Linux would name the running file "(deleted)".
pub fn restart(exe: &Path) {
    let _ = std::process::Command::new(exe).args(std::env::args_os().skip(1)).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare() {
        assert!(is_newer("v0.2.0", "0.1.9"));
        assert!(is_newer("v1.0", "0.9.9"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("v0.1.0", "0.2.0"));
        assert!(!is_newer("nightly", "0.1.0"));
        assert_eq!(parse_version("v1.2.3-beta"), Some((1, 2, 3)));
    }

    #[test]
    fn checksums_are_read_like_sha256sum_writes_them() {
        let list = "abc123  diskmap-x86_64-linux\nDEF456 *diskmap-x86_64-windows.exe\n";
        assert_eq!(expected_hash(list, "diskmap-x86_64-linux").as_deref(), Some("abc123"));
        assert_eq!(expected_hash(list, "diskmap-x86_64-windows.exe").as_deref(), Some("def456"));
        assert_eq!(expected_hash(list, "other"), None);
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn assets_are_named_per_system() {
        let name = asset_name("notifctl");
        assert!(name == "notifctl-x86_64-linux" || name == "notifctl-x86_64-windows.exe");
    }

    #[test]
    fn the_new_file_goes_beside_the_old_one() {
        let dir = std::env::temp_dir().join(format!("release-updater-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("launcher");
        std::fs::write(&target, b"old").unwrap();
        let new = write_beside(&target, b"new").unwrap();
        assert_eq!(new, dir.join("launcher.new"));
        std::fs::rename(&new, &target).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
