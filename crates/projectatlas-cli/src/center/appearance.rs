//! User-scoped appearance for the local web UI. No repository path or browser origin owns it.

use crate::project_state::require_regular;
use cap_fs_ext::{DirExt, FollowSymlinks, OpenOptionsFollowExt};
use cap_std::fs::{Dir, OpenOptions};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// Built-ins cannot be overwritten by an import.
const BUILT_INS: [&str; 3] = ["Dark", "Light", "ProjectAtlas Classic"];
/// Keep a corrupt preference file out of the web server's request budget.
const MAX_BYTES: u64 = 64 * 1024;
/// Only this fixed file can be replaced by a browser save.
const GALLERY: &str = "center-appearance-v1.json";

/// A manual selection wins across checkouts. Preserve Classic for workspaces from
/// before initialization provenance existed.
pub(super) const fn initial_theme(created: Option<i64>) -> &'static str {
    if created.is_some() {
        BUILT_INS[0]
    } else {
        BUILT_INS[2]
    }
}

/// Plain names, never CSS fragments or external resources.
fn label(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 96
        && value.trim() == value
        && value
            .chars()
            .all(|c| c.is_alphanumeric() || " _-+.".contains(c))
}

/// The selected native color scheme.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Variant {
    /// Dark window chrome.
    Dark,
    /// Light window chrome.
    Light,
}

/// UI and source fonts are resolved locally by the browser.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fonts {
    /// Interface font.
    ui: Option<String>,
    /// Source font.
    code: Option<String>,
}

/// Explicit diff and annotation colors.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SemanticColors {
    /// Added code.
    diff_added: String,
    /// Removed code.
    diff_removed: String,
    /// Skill emphasis.
    skill: String,
}

/// Persist only the supported Codex theme data.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Palette {
    /// Window background.
    surface: String,
    /// Primary foreground.
    ink: String,
    /// Highlight color.
    accent: String,
    /// Surface separation.
    contrast: u8,
    /// Native opacity preference, retained on hosts with opaque windows.
    opaque_windows: bool,
    /// Local font choices.
    fonts: Fonts,
    /// Meaningful accents.
    semantic_colors: SemanticColors,
}

/// Compatible export body. Names and provenance stay outside the payload.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Export {
    /// Code palette identifier.
    code_theme_id: String,
    /// Native appearance.
    variant: Variant,
    /// Validated values only.
    theme: Palette,
}

impl Export {
    /// The loopback client is an untrusted writer, even after authentication.
    fn valid(&self) -> bool {
        let p = &self.theme;
        let s = &p.semantic_colors;
        p.contrast <= 100
            && label(&self.code_theme_id)
            && [&p.fonts.ui, &p.fonts.code]
                .into_iter()
                .flatten()
                .all(|v| label(v))
            && [
                &p.surface,
                &p.ink,
                &p.accent,
                &s.diff_added,
                &s.diff_removed,
                &s.skill,
            ]
            .into_iter()
            .all(|v| {
                v.len() == 7
                    && v.starts_with('#')
                    && v.bytes().skip(1).all(|c| c.is_ascii_hexdigit())
            })
    }
}

/// A named entry in the local gallery.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    /// User-chosen display name.
    name: String,
    /// True for imported palettes.
    imported: bool,
    /// Data for the compatible round trip.
    payload: Export,
}

/// Settings are reusable across repositories. Never persist an anchor, a
/// group path, a search term or a continuation from the selected checkout.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct GraphPreset {
    /// Display name selected by the reader.
    name: String,
    /// Included file classifications.
    selection: crate::ContentSelection,
    /// Link orientation hints.
    arrows: Arrows,
    /// Use the screen-reader friendly list in place of the diagram.
    list: bool,
    /// Filters belonging to the selected layout.
    view: GraphView,
}

/// Visible arrowheads never change the underlying traversal.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Arrows {
    /// Contextual in the network, explicit in the dependency diagram.
    Auto,
    /// Show direction on all links.
    Always,
    /// Leave direction in the evidence panel.
    Off,
}

/// Network point size for a scoped summary.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Metric {
    /// Number of distinct neighbors.
    Degree,
    /// Sample `PageRank`.
    Rank,
}

/// The local graph selector exposes a subset of service relationship kinds.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum LinkFilter {
    /// Code invocation.
    Calls,
    /// Module dependency.
    Imports,
    /// Explicit documentation link.
    Documents,
}

/// Each layout persists only controls the user can restore.
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum GraphView {
    /// Repository network.
    Network {
        /// Use the 3D camera.
        orbit: bool,
        /// Point sizing.
        metric: Metric,
        /// Show only files with no connections in this sample.
        isolated: bool,
    },
    /// A neighborhood around the active selection.
    Local {
        /// Radial layout instead of the dependency diagram.
        focus: bool,
        /// Forward links or backlinks.
        direction: crate::RelationDirection,
        /// Limit to one relationship kind.
        relation: Option<LinkFilter>,
        /// Breadth-first traversal depth.
        depth: u8,
    },
}

/// A browser must submit the revision it actually read.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Gallery {
    /// Compare before replacing the gallery in a different window.
    revision: u32,
    /// Built-in or saved display name.
    active: String,
    /// Custom palettes only.
    saved: Vec<Saved>,
    /// Optional for galleries saved before graph presets were introduced.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    presets: Vec<GraphPreset>,
}

impl Gallery {
    /// Check selection, capacity and unique names before using any value.
    fn validate(&self) -> io::Result<()> {
        let mut names = BUILT_INS.map(str::to_lowercase).to_vec();
        if self.saved.len() > 32
            || self.presets.len() > 32
            || !(BUILT_INS.contains(&self.active.as_str())
                || self.saved.iter().any(|entry| entry.name == self.active))
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        for entry in &self.saved {
            let key = entry.name.to_lowercase();
            if !label(&entry.name) || names.contains(&key) || !entry.payload.valid() {
                return Err(io::ErrorKind::InvalidData.into());
            }
            names.push(key);
        }
        names.clear();
        for preset in &self.presets {
            let key = preset.name.to_lowercase();
            if !label(&preset.name)
                || names.contains(&key)
                || matches!(preset.view, GraphView::Local { depth, .. } if !(1..=4).contains(&depth))
            {
                return Err(io::ErrorKind::InvalidData.into());
            }
            names.push(key);
        }
        Ok(())
    }

    /// Missing preferences are normal. Never repair malformed data by overwriting it.
    fn read(opened: io::Result<File>, initial: &str) -> io::Result<Self> {
        let file = match opened {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Ok(Self {
                    revision: 0,
                    active: initial.to_owned(),
                    saved: Vec::new(),
                    presets: Vec::new(),
                });
            }
            result => result?,
        };
        let mut bytes = Vec::new();
        file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let current: Self = serde_json::from_slice(&bytes)?;
        current.validate()?;
        Ok(current)
    }
}

/// Refuse indirect preference and lock files on the opened handle. A metadata
/// check before opening alone would allow a substitution or a blocking FIFO.
fn profile_file(folder: &Dir, name: &str, options: &mut OpenOptions) -> io::Result<File> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use cap_std::fs::OpenOptionsExt;
        use rustix::fs::OFlags;
        options.custom_flags((OFlags::NONBLOCK | OFlags::NOCTTY).bits().cast_signed());
    }
    let file = folder
        .open_with(name, options.follow(FollowSymlinks::No))?
        .into_std();
    require_regular(Path::new(name), &file.metadata()?)?;
    Ok(file)
}

/// Select the user's native configuration directory, independent of the checkout.
fn directory() -> io::Result<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::home_dir().map(|home| home.join("Library/Application Support"));
    #[cfg(not(any(windows, target_os = "macos")))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::home_dir().map(|home| home.join(".config")));
    let base = base.ok_or(io::ErrorKind::NotFound)?;
    if !base.is_absolute()
        || base
            .components()
            .any(|c| c == std::path::Component::ParentDir)
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(base)
}

/// The launch environment owns the configuration root. Hold its direct child
/// across the lock, read and replacement, even if the directory is moved.
fn profile(base: &Path, create: bool) -> io::Result<Dir> {
    let authority = cap_std::ambient_authority();
    if create {
        Dir::create_ambient_dir_all(base, authority)?;
    }
    let parent = Dir::open_ambient_dir(base, authority)?;
    let name = "ProjectAtlas";
    if create
        && let Err(error) = parent.create_dir(name)
        && error.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(error);
    }
    parent.open_dir_nofollow(name)
}

/// Open only the fixed gallery in the held directory.
fn open_gallery(dir: &Dir) -> io::Result<File> {
    profile_file(dir, GALLERY, OpenOptions::new().read(true))
}

/// Validate before creating anything. Reads never initialize the profile.
fn update(base: &Path, save: Option<serde_json::Value>, initial: &str) -> io::Result<String> {
    let Some(value) = save else {
        let file = profile(base, false).and_then(|dir| open_gallery(&dir));
        return Ok(serde_json::to_string(&Gallery::read(file, initial)?)?);
    };
    let next: Gallery = serde_json::from_value(value)?;
    next.validate()?;
    publish(&profile(base, true)?, next, initial)
}

/// Compare the saved revision under a cross-process lock and replace it atomically.
fn publish(folder: &Dir, mut next: Gallery, initial: &str) -> io::Result<String> {
    let lock = profile_file(
        folder,
        "center-appearance.lock",
        OpenOptions::new().create(true).truncate(false).write(true),
    )?;
    lock.try_lock().map_err(io::Error::from)?;
    if next.revision != Gallery::read(open_gallery(folder), initial)?.revision {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    next.revision = next
        .revision
        .checked_add(1)
        .ok_or(io::ErrorKind::InvalidData)?;
    let data = serde_json::to_string(&next)?;
    if data.len() as u64 > MAX_BYTES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    // Keep creation, replacement and failure cleanup relative to the same handle.
    let nonce = getrandom::u64().map_err(io::Error::other)?;
    let staging = format!(".appearance-{nonce:016x}.tmp");
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = folder.open_with(&staging, options.create_new(true).write(true))?;
    let result = file
        .write_all(data.as_bytes())
        .and_then(|()| file.sync_all())
        .and_then(|()| folder.rename(&staging, folder, GALLERY));
    if let Err(error) = result {
        drop(file);
        let _cleanup = folder.remove_file(&staging);
        return Err(error);
    }
    Ok(data)
}

/// Only the authenticated local browser reaches this route.
pub(super) fn preferences(save: Option<serde_json::Value>, initial: &str) -> io::Result<String> {
    update(&directory()?, save, initial)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    fn require(ok: bool, reason: &str) -> io::Result<()> {
        if ok {
            Ok(())
        } else {
            Err(io::Error::other(reason.to_owned()))
        }
    }

    #[cfg(unix)]
    #[test]
    fn preferences_stay_with_the_open_profile_after_a_directory_swap() -> io::Result<()> {
        use std::os::unix::fs::symlink;
        let home = tempfile::tempdir()?;
        let base = home.path();
        let held = profile(base, true)?;
        let original = base.join("original");
        let redirected = base.join("redirected");
        fs::create_dir(&redirected)?;
        fs::rename(base.join("ProjectAtlas"), &original)?;
        symlink(&redirected, base.join("ProjectAtlas"))?;
        let saved = json!({"revision":0,"active":"Dark","saved":[]});
        publish(&held, serde_json::from_value(saved.clone())?, "Dark")?;
        require(
            original.join(GALLERY).is_file() && redirected.read_dir()?.next().is_none(),
            "replacement escaped the open profile",
        )?;
        require(update(base, None, "Dark").is_err(), "followed profile link")?;
        let other = base.join("other");
        fs::write(&other, saved.to_string())?;
        symlink(&other, redirected.join("center-appearance.lock"))?;
        fs::remove_file(base.join("ProjectAtlas"))?;
        fs::rename(&redirected, base.join("ProjectAtlas"))?;
        require(
            update(base, Some(saved), "Dark").is_err(),
            "followed lock link",
        )?;
        symlink(&other, base.join("ProjectAtlas").join(GALLERY))?;
        require(
            update(base, None, "Dark").is_err(),
            "followed preferences link",
        )
    }

    #[test]
    fn only_a_valid_current_gallery_replaces_saved_preferences()
    -> Result<(), Box<dyn std::error::Error>> {
        let home = tempfile::tempdir()?;
        let root = home.path().join("prefs");
        let write = |change| update(&root, change, initial_theme(Some(26)));
        let empty = write(None)?;
        let legacy = || update(&root, None, initial_theme(None));
        require(
            serde_json::from_str::<Gallery>(&legacy()?)?.active == "ProjectAtlas Classic"
                && serde_json::from_str::<Gallery>(&empty)?.active == "Dark",
            "default ignored workspace history",
        )?;
        require(!root.exists(), "read created settings")?;
        let mut next: serde_json::Value = serde_json::from_str(&empty)?;
        next["active"] = json!("Night");
        next["saved"] = json!([{"name":"Night","imported":true,"payload":{"variant":"dark","codeThemeId":"test",
            "theme":{"surface":"#112233","ink":"#ffffff","accent":"#77ccff","contrast":50,
            "opaqueWindows":false,"fonts":{"ui":null,"code":"SF Mono"},
            "semanticColors":{"diffAdded":"#00ff00","diffRemoved":"#ff0000","skill":"#4488ff"}}}}]);
        next["presets"] = json!([{"name":"Backlinks","selection":"both","arrows":"auto","list":false,
            "view":{"kind":"local","direction":"inbound","focus":true,"depth":4,"relation":"documents"}}]);
        let saved = write(Some(next.clone()))?;
        require(legacy()? == saved, "manual selection lost across projects")?;
        require(
            write(Some(next.clone())).is_err(),
            "stale settings replaced current preferences",
        )?;
        next["revision"] = json!(1);
        for (path, bad) in [
            ("/saved/0/name", json!("Light")),
            ("/active", json!("missing")),
            ("/presets/0/arrows", json!("unrecognized")),
            ("/presets/0/view/depth", json!(5)),
            (
                "/presets/0/view",
                json!({"kind":"network","orbit":true,"metric":"degree","isolated":false,"path":"secret"}),
            ),
            ("/saved/0/payload/theme/accent", json!("url(bad)")),
            ("/saved/0/payload/theme/contrast", json!(101)),
            ("/saved/0/payload/theme/fonts/ui", json!("font; color:red")),
        ] {
            let mut invalid = next.clone();
            *invalid.pointer_mut(path).ok_or("test field")? = bad;
            require(write(Some(invalid)).is_err(), path)?;
        }
        require(write(None)? == saved, "invalid gallery was saved")?;
        let file = root.join("ProjectAtlas").join(GALLERY);
        fs::write(&file, b"{")?;
        require(write(Some(next)).is_err(), "replaced damaged file")?;
        require(fs::read(file)? == b"{", "damaged preferences lost")?;
        Ok(())
    }
}
