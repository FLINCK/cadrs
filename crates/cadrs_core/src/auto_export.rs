//! **Automatic exports**: what is exported, and where, each time a document gets a new version.
//! It is the person's, not a document's, kept beside the preferences in
//! `<store root>/auto_export.ron` (the preferences are a plain value to copy, and these are
//! texts), and set in Preferences › Exports.
//!
//! With [`AutoExport::drawings`] on, each drawing's sheet named [`AutoExport::pdf_sheet`] is
//! written as PDF and its sheet named [`AutoExport::dxf_sheet`] as DXF, into
//! [`AutoExport::folder`]; an empty name exports no sheet in that format.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The file the settings live in, in the document store's root.
pub const AUTO_EXPORT_FILE: &str = "auto_export.ron";

/// The automatic exports' settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoExport {
    /// Drawings are exported when their document gets a new version.
    #[serde(default)]
    pub drawings: bool,
    /// The folder the files go to.
    #[serde(default)]
    pub folder: String,
    /// The name of the sheet exported as PDF.
    #[serde(default)]
    pub pdf_sheet: String,
    /// The name of the sheet exported as DXF.
    #[serde(default)]
    pub dxf_sheet: String,
}

impl AutoExport {
    /// The file in a store root.
    pub fn path(root: &Path) -> PathBuf {
        root.join(AUTO_EXPORT_FILE)
    }

    /// Reads the settings from a store root; the defaults when there is no file or it can't be
    /// read.
    pub fn load(root: &Path) -> Self {
        cadrs_fs::read_to_string(Self::path(root))
            .ok()
            .and_then(|s| ron::from_str::<Self>(&s).ok())
            .unwrap_or_default()
    }

    /// Writes the settings into a store root.
    pub fn save(&self, root: &Path) -> io::Result<()> {
        let text = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(io::Error::other)?;
        cadrs_fs::create_dir_all(root)?;
        let path = Self::path(root);
        let tmp = path.with_extension("tmp");
        cadrs_fs::write(&tmp, text)?;
        cadrs_fs::rename(&tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_are_kept_in_the_store_root() {
        let dir = std::env::temp_dir().join(format!("cadrs-auto-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(AutoExport::load(&dir), AutoExport::default());
        assert!(!AutoExport::default().drawings);
        let s = AutoExport {
            drawings: true,
            folder: "/home/me/exports".into(),
            pdf_sheet: "Sheet 1".into(),
            dxf_sheet: "Flat pattern".into(),
        };
        s.save(&dir).unwrap();
        assert_eq!(AutoExport::load(&dir), s);
        // A file with only some fields reads the rest as the defaults.
        std::fs::write(AutoExport::path(&dir), "(drawings: true)").unwrap();
        assert_eq!(
            AutoExport::load(&dir),
            AutoExport {
                drawings: true,
                ..AutoExport::default()
            }
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
