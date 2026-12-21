//! User-scoped appearance for the local web UI. No repository path or browser origin owns it.

use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// Built-ins cannot be overwritten by an import.
const BUILT_INS: [&str; 3] = ["Dark", "Light", "ProjectAtlas Classic"];
/// Keep a corrupt preference file out of the web server's request budget.
const MAX_BYTES: u64 = 64 * 1024;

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
}

impl Gallery {
    /// Check selection, capacity and unique names before using any value.
    fn validate(&self) -> io::Result<()> {
        let mut names = BUILT_INS.map(str::to_lowercase).to_vec();
        if self.saved.len() > 32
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
        Ok(())
    }

    /// Missing preferences are normal. Never repair malformed data by overwriting it.
    fn read(path: &Path, initial: &str) -> io::Result<Self> {
        match path.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Ok(Self {
                    revision: 0,
                    active: initial.to_owned(),
                    saved: Vec::new(),
                });
            }
            Ok(meta) if !meta.is_file() || meta.len() > MAX_BYTES => {
                return Err(io::ErrorKind::InvalidData.into());
            }
            Err(e) => return Err(e),
            Ok(_) => {}
        }
        let mut bytes = Vec::new();
        File::open(path)?
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let current: Self = serde_json::from_slice(&bytes)?;
        current.validate()?;
        Ok(current)
    }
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
    Ok(base
        .filter(|p| p.is_absolute())
        .ok_or(io::ErrorKind::NotFound)?
        .join("ProjectAtlas"))
}

/// Return current preferences or publish a complete revision under a cross-process lock.
fn update(folder: &Path, save: Option<serde_json::Value>, initial: &str) -> io::Result<String> {
    let path = folder.join("center-appearance-v1.json");
    let Some(value) = save else {
        return Ok(serde_json::to_string(&Gallery::read(&path, initial)?)?);
    };
    let mut next: Gallery = serde_json::from_value(value)?;
    next.validate()?;
    fs::create_dir_all(folder)?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(folder.join("center-appearance.lock"))?;
    lock.try_lock().map_err(io::Error::from)?;
    if next.revision != Gallery::read(&path, initial)?.revision {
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
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(data.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist(path)?;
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

    fn require(ok: bool, reason: &str) -> io::Result<()> {
        if ok {
            Ok(())
        } else {
            Err(io::Error::other(reason.to_owned()))
        }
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
            ("/saved/0/payload/theme/accent", json!("url(bad)")),
            ("/saved/0/payload/theme/contrast", json!(101)),
            ("/saved/0/payload/theme/fonts/ui", json!("font; color:red")),
        ] {
            let mut invalid = next.clone();
            *invalid.pointer_mut(path).ok_or("test field")? = bad;
            require(write(Some(invalid)).is_err(), path)?;
        }
        require(write(None)? == saved, "invalid gallery was saved")?;
        let file = root.join("center-appearance-v1.json");
        fs::write(&file, b"{")?;
        require(write(Some(next)).is_err(), "replaced damaged file")?;
        require(fs::read(file)? == b"{", "damaged preferences lost")?;
        Ok(())
    }
}
