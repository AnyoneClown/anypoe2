//! Newer versions of the program: they are releases on GitHub, and each of them has a setup that puts the new version
//! in the place of the old one.
//!
//! Nothing is loaded or started by itself. The program only asks whether there is a newer version, and the player
//! decides.

mod sum;

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use std::{env, fs};

const LATEST: &str = "https://api.github.com/repos/AnyoneClown/anypoe2/releases/latest";
/// Whatever an answer says, a setup comes from nowhere else.
const DOWNLOADS: &str = "https://github.com/AnyoneClown/anypoe2/releases/download/";
const PAGE: &str = "https://github.com/AnyoneClown/anypoe2/releases/latest";
/// The names of the setup in a release and in the folder for temporary files.
const SETUP: &str = "waystone-pricer-setup.exe";
/// The setup leaves this next to the program. A copy without it was built or put there by hand.
const UNINSTALLER: &str = "unins000.exe";
/// It is several times smaller than this.
const MOST_BYTES: u64 = 100_000_000;
const PATIENCE: Duration = Duration::from_secs(600);

/// A version newer than this one.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    /// `0.5.0`
    pub version: String,
    /// Where to read what is new, and to get it by hand.
    pub page: String,
    /// `None`: this copy of the program cannot be replaced by a setup.
    pub setup: Option<Setup>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    url: String,
    size: u64,
    /// SHA-256, as GitHub has worked it out.
    sum: String,
}

/// Asks GitHub, from the own connection. `None`: there is nothing newer.
pub fn latest() -> Result<Option<Release>, String> {
    let request = net::own_agent().get(LATEST).header("Accept", "application/vnd.github+json");
    let response = request.call().map_err(|error| net::reason(&error))?;
    match response.status().as_u16() {
        200 => {}
        404 => return Ok(None), // nothing has been released yet
        status => return Err(format!("GitHub answered {status}")),
    }
    let body = net::receive(response).map_err(|error| net::reason(&error))?;
    let answer = serde_json::from_str(&body).map_err(|_| "GitHub has sent something unreadable")?;
    Ok(newer(&answer, env!("CARGO_PKG_VERSION"), is_installed()))
}

fn is_installed() -> bool {
    env::current_exe().is_ok_and(|program| program.with_file_name(UNINSTALLER).exists())
}

fn newer(answer: &Value, own: &str, is_installed: bool) -> Option<Release> {
    let version = answer["tag_name"].as_str()?.trim_start_matches('v');
    if numbers(version)? <= numbers(own)? {
        return None;
    }
    let setup = |asset: &Value| {
        Some(Setup {
            url: asset["browser_download_url"].as_str().filter(|url| url.starts_with(DOWNLOADS))?.into(),
            size: asset["size"].as_u64().filter(|size| *size <= MOST_BYTES)?,
            sum: asset["digest"].as_str()?.strip_prefix("sha256:")?.to_ascii_lowercase(),
        })
    };
    let asset = answer["assets"].as_array().into_iter().flatten().find(|asset| asset["name"] == SETUP);
    Some(Release { version: version.into(), page: PAGE.into(), setup: asset.filter(|_| is_installed).and_then(setup) })
}

/// `0.10.2` → `[0, 10, 2]`
fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|part| part.parse().ok());
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}

fn place() -> PathBuf {
    env::temp_dir().join(SETUP)
}

/// Loads the setup and returns where it is. What is not exactly the file of the release is not kept.
pub fn download(setup: &Setup) -> Result<PathBuf, String> {
    let request = net::own_agent().get(&setup.url).config().timeout_global(Some(PATIENCE)).build();
    let mut response = request.call().map_err(|error| net::reason(&error))?;
    if response.status().as_u16() != 200 {
        return Err(format!("GitHub answered {}", response.status().as_u16()));
    }
    let bytes = response.body_mut().with_config().limit(MOST_BYTES).read_to_vec().map_err(|error| net::reason(&error))?;
    save(&bytes, setup, &place())
}

fn save(bytes: &[u8], setup: &Setup, path: &Path) -> Result<PathBuf, String> {
    if bytes.len() as u64 != setup.size || sum::sha256(bytes).as_deref() != Some(&setup.sum) {
        return Err("the file is damaged".into());
    }
    fs::write(path, bytes).map_err(|error| error.to_string())?;
    Ok(path.into())
}

/// Starts the setup. It waits until the program is closed, and starts the new version in the end. Halfway through nobody
/// should cancel it.
pub fn start(setup: &Path) -> Result<(), String> {
    let mut command = Command::new(setup);
    command.args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/NOCANCEL", "/SP-"]);
    command.spawn().map(drop).map_err(|error| error.to_string())
}

/// Takes away the setup that has brought this version.
pub fn clean() {
    let _ = fs::remove_file(place()); // it is usually not there
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn release(tag: &str) -> Value {
        json!({"tag_name": tag, "assets": [
            {"name": "waystone-pricer.exe", "browser_download_url": format!("{DOWNLOADS}{tag}/waystone-pricer.exe"), "size": 5, "digest": null},
            {"name": SETUP, "browser_download_url": format!("{DOWNLOADS}{tag}/{SETUP}"), "size": 3, "digest": format!("sha256:{ABC}")},
        ]})
    }

    #[test]
    fn only_a_newer_version_is_offered() {
        let version = |tag: &str| newer(&release(tag), "0.9.1", true).map(|release| release.version);
        assert_eq!([version("v0.9.2"), version("v0.10.0"), version("1.0.0")], ["0.9.2", "0.10.0", "1.0.0"].map(|v| Some(v.into())));
        for tag in ["v0.9.1", "v0.8.9", "v0.9", "v0.9.2-beta", "v1.0.0.0", "nightly", ""] {
            assert_eq!(version(tag), None, "{tag}");
        }
        assert_eq!(newer(&json!({"message": "Not Found"}), "0.9.1", true), None);
        assert!(numbers(env!("CARGO_PKG_VERSION")).is_some());
    }

    #[test]
    fn a_copy_that_was_not_installed_is_not_replaced() {
        assert!(newer(&release("v1.0.0"), "0.9.1", true).unwrap().setup.is_some());
        assert_eq!(newer(&release("v1.0.0"), "0.9.1", false).unwrap().setup, None);
    }

    #[test]
    fn a_setup_from_another_place_or_without_a_sum_is_not_used() {
        for (key, value) in
            [("browser_download_url", json!("https://example.com/setup.exe")), ("digest", json!(null)), ("size", json!(1e12 as u64))]
        {
            let mut answer = release("v1.0.0");
            answer["assets"][1][key] = value;
            assert_eq!(newer(&answer, "0.9.1", true).unwrap().setup, None, "{key}");
        }
    }

    #[test]
    fn a_damaged_setup_is_not_kept() {
        let path = env::temp_dir().join(format!("waystone-pricer-test-{}.exe", std::process::id()));
        let setup = newer(&release("v1.0.0"), "0.9.1", true).unwrap().setup.unwrap();
        for damaged in ["abd", "ab", ""] {
            assert!(save(damaged.as_bytes(), &setup, &path).is_err() && !path.exists());
        }
        assert_eq!(save(b"abc", &setup, &path), Ok(path.clone()));
        fs::remove_file(path).unwrap();
    }
}
