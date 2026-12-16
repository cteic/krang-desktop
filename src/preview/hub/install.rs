//! Installing the hub: one exact version, into the app's own folder, with
//! no install scripts run, and only after the person pressed the button.

use std::path::Path;
use std::time::Duration;

use super::{PACKAGE, REGISTRY, SIZE, Setup, VERSION, command};

/// How long npm may take. 80 MB on a slow line takes a while.
const WITHIN: Duration = Duration::from_secs(600);

/// What npm is asked to do. `--ignore-scripts`: the package's own scripts
/// never run. `--save-exact`: the version stays the one named.
pub fn args() -> Vec<String> {
    vec![
        String::from("install"),
        String::from("--ignore-scripts"),
        String::from("--save-exact"),
        format!("{PACKAGE}@{VERSION}"),
    ]
}

/// What the person is told before they press Install.
pub fn question() -> String {
    format!(
        "Installs {PACKAGE} {VERSION}, {SIZE}, from {} with npm, into device-hub in this app's state folder. Its install scripts are not run. Nothing else on this Mac changes.",
        REGISTRY
            .trim_start_matches("https://")
            .trim_end_matches('/'),
    )
}

/// The folder it goes in, when it is inside the home folder, written with
/// `~`. Elsewhere, such as a test's made-up folder, it is not shown.
pub fn folder_shown(setup: &Setup) -> Option<String> {
    Some(crate::style::tilde(&setup.folder)).filter(|shown| shown.starts_with('~'))
}

/// Words npm uses when it could not reach the registry.
const OFFLINE: [&str; 6] = [
    "ENOTFOUND",
    "EAI_AGAIN",
    "ECONNREFUSED",
    "ECONNRESET",
    "ETIMEDOUT",
    "ENETUNREACH",
];

/// One plain line for a failed install.
pub fn failure(said: &str) -> String {
    if OFFLINE.iter().any(|word| said.contains(word)) {
        return String::from(
            "npm could not reach registry.npmjs.org. Check the network, then press Install again.",
        );
    }
    let last = said
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .unwrap_or("npm stopped without saying why");
    format!("The install did not finish: {last}")
}

/// Writes the folder's own `package.json`, so npm installs here and not in
/// a project above it, and an empty npm settings file, so the person's own
/// settings, which may hold a token, are not read.
fn prepare(folder: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))?;
    }
    let manifest = folder.join("package.json");
    if !manifest.exists() {
        std::fs::write(
            manifest,
            "{\"name\":\"krang-device-hub\",\"private\":true}\n",
        )?;
    }
    std::fs::write(folder.join(".npmrc"), "")
}

/// Installs the hub. Called only from a press of Install.
pub async fn install(setup: &Setup) -> Result<(), String> {
    let npm = setup
        .npm
        .as_ref()
        .ok_or("npm was not found. It comes with Node.js.")?;
    prepare(&setup.folder).map_err(|error| format!("The hub's folder was not made: {error}"))?;
    let userconfig = setup.folder.join(".npmrc");
    let mut npm = command(setup, npm);
    npm.args(args())
        .current_dir(&setup.folder)
        .env("npm_config_registry", REGISTRY)
        .env("npm_config_userconfig", &userconfig)
        .env("npm_config_fund", "false")
        .env("npm_config_audit", "false")
        .env("npm_config_update_notifier", "false");
    let done = tokio::time::timeout(WITHIN, npm.output())
        .await
        .map_err(|_| String::from("npm gave no answer in 10 minutes"))?
        .map_err(|error| format!("npm did not start: {error}"))?;
    if !done.status.success() {
        let mut said = String::from_utf8_lossy(&done.stderr).into_owned();
        said.push_str(&String::from_utf8_lossy(&done.stdout));
        return Err(failure(&said));
    }
    match setup.installed() {
        true => Ok(()),
        false => Err(format!(
            "npm finished, and {PACKAGE} {VERSION} is not in the folder."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn script(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("scripts")
            .join(name)
    }

    fn setup(folder: &Path) -> Setup {
        Setup {
            node: Some(script("fake-node")),
            npm: Some(script("fake-npm")),
            folder: folder.to_path_buf(),
            path: String::from("/usr/bin:/bin"),
            home: None,
        }
    }

    #[test]
    fn the_version_is_exact_and_no_script_runs() {
        assert_eq!(
            args(),
            [
                "install",
                "--ignore-scripts",
                "--save-exact",
                "expo-device-hub@0.28.0"
            ]
        );
        let asked = question();
        for said in ["0.28.0", "80 MB", "from registry.npmjs.org", "device-hub"] {
            assert!(asked.contains(said), "{asked}");
        }
        let elsewhere = setup(Path::new("/demo/state/device-hub"));
        assert_eq!(folder_shown(&elsewhere), None);
        if let Some(home) = dirs::home_dir() {
            let inside = setup(&home.join("Library/demo/device-hub"));
            assert_eq!(
                folder_shown(&inside).as_deref(),
                Some("~/Library/demo/device-hub")
            );
        }
    }

    #[test]
    fn no_network_is_said_plainly() {
        let said = "npm error code ENOTFOUND\nnpm error network request failed\n";
        assert!(failure(said).starts_with("npm could not reach"));
        assert_eq!(
            failure("npm error code E403\nnpm error 403 Forbidden\n"),
            "The install did not finish: npm error 403 Forbidden"
        );
    }

    #[tokio::test]
    async fn the_stand_in_npm_installs_the_exact_version_into_the_folder() {
        let folder = std::env::temp_dir().join(format!("krang-hub-npm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let setup = setup(&folder);
        assert!(!setup.installed());
        assert_eq!(install(&setup).await, Ok(()));
        assert!(setup.installed());
        // What npm was asked, as the stand-in wrote it down.
        let told = std::fs::read_to_string(folder.join("npm-told")).unwrap_or_default();
        assert_eq!(
            told.trim(),
            "install --ignore-scripts --save-exact expo-device-hub@0.28.0 registry=https://registry.npmjs.org/"
        );
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn no_network_fails_with_one_line_and_nothing_installed() {
        let folder = std::env::temp_dir().join(format!("krang-hub-off-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let setup = setup(&folder);
        // The stand-in reads how to behave from the folder: the app passes
        // npm no variable of its own.
        let _ = std::fs::create_dir_all(&folder);
        let _ = std::fs::write(folder.join("fake-mode"), "offline");
        let failed = install(&setup).await;
        assert!(
            failed
                .as_ref()
                .is_err_and(|why| why.starts_with("npm could not reach")),
            "{failed:?}"
        );
        assert!(!setup.installed());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
