//! Plugin packages: a `.rogueplugin` file (a zip) or a folder with
//! `plugin.json` at the top (or inside one top folder). Only plain text and
//! image files are accepted; sizes and paths are checked before anything
//! is written to disk.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

use rogue_studio_core::plugins::{MAX_FILES, MAX_MAIN_BYTES, MAX_PACKAGE_BYTES, Manifest, valid_path};

#[derive(Debug, Clone)]
pub struct Package {
    pub manifest: Manifest,
    /// Relative path → contents.
    pub files: BTreeMap<String, Vec<u8>>,
    /// SHA-256 of the package (file bytes, or the sorted folder contents).
    pub sha256: String,
}

const EXTENSIONS: &[&str] = &["js", "json", "html", "css", "txt", "md", "png", "jpg", "jpeg", "gif", "webp", "svg"];
const TEXT: &[&str] = &["js", "json", "html", "css", "txt", "md", "svg"];

fn hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

impl Package {
    pub fn read(path: &Path) -> Result<Package, String> {
        if path.is_dir() {
            return Self::read_dir(path);
        }
        let bytes = std::fs::read(path).map_err(|e| format!("Can't read {}: {e}", path.display()))?;
        Self::from_zip(&bytes)
    }

    pub fn from_zip(bytes: &[u8]) -> Result<Package, String> {
        if bytes.len() > MAX_PACKAGE_BYTES {
            return Err("The plugin package is larger than 5 MB.".into());
        }
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| "This isn't a plugin package (.rogueplugin or .zip).".to_string())?;
        if archive.len() > MAX_FILES * 2 {
            return Err(format!("The package has more than {MAX_FILES} files."));
        }
        let mut files = BTreeMap::new();
        let mut total = 0usize;
        for i in 0..archive.len() {
            let mut f = archive.by_index(i).map_err(|e| e.to_string())?;
            if f.is_dir() {
                continue;
            }
            let name = f.name().map_err(|_| "A file name in the package can't be read.".to_string())?.to_string();
            // Junk from archivers is skipped rather than refused.
            if name.starts_with("__MACOSX/") || name.ends_with(".DS_Store") || name.ends_with("Thumbs.db") {
                continue;
            }
            if f.is_symlink() {
                return Err(format!("\"{name}\" is a link; links aren't allowed in plugins."));
            }
            if !valid_path(&name) {
                return Err(format!("\"{name}\" isn't a safe path."));
            }
            let mut data = Vec::new();
            (&mut f).take((MAX_PACKAGE_BYTES - total + 1) as u64).read_to_end(&mut data).map_err(|e| e.to_string())?;
            total += data.len();
            if total > MAX_PACKAGE_BYTES {
                return Err("The plugin is larger than 5 MB unpacked.".into());
            }
            files.insert(name, data);
        }
        let digest = ring::digest::digest(&ring::digest::SHA256, bytes);
        Self::finish(files, hex(digest.as_ref()))
    }

    fn read_dir(dir: &Path) -> Result<Package, String> {
        let mut files = BTreeMap::new();
        let mut total = 0usize;
        fn walk(base: &Path, dir: &Path, files: &mut BTreeMap<String, Vec<u8>>, total: &mut usize) -> Result<(), String> {
            for e in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
                let e = e.map_err(|e| e.to_string())?;
                let t = e.file_type().map_err(|e| e.to_string())?;
                let p = e.path();
                if t.is_symlink() {
                    return Err(format!("{} is a link; links aren't allowed in plugins.", p.display()));
                }
                if t.is_dir() {
                    walk(base, &p, files, total)?;
                    continue;
                }
                let rel = p.strip_prefix(base).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
                if rel.ends_with(".DS_Store") || rel.ends_with("Thumbs.db") {
                    continue;
                }
                let data = std::fs::read(&p).map_err(|e| e.to_string())?;
                *total += data.len();
                if *total > MAX_PACKAGE_BYTES || files.len() >= MAX_FILES {
                    return Err("The plugin folder is too large (5 MB, 200 files).".into());
                }
                files.insert(rel, data);
            }
            Ok(())
        }
        walk(dir, dir, &mut files, &mut total)?;
        let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
        for (k, v) in &files {
            ctx.update(k.as_bytes());
            ctx.update(&[0]);
            ctx.update(&(v.len() as u64).to_le_bytes());
            ctx.update(v);
        }
        Self::finish(files, hex(ctx.finish().as_ref()))
    }

    fn finish(mut files: BTreeMap<String, Vec<u8>>, sha256: String) -> Result<Package, String> {
        // plugin.json at the top, or everything inside one folder.
        if !files.contains_key("plugin.json") {
            let tops: std::collections::BTreeSet<&str> = files.keys().map(|k| k.split('/').next().unwrap_or("")).collect();
            let prefix = match tops.iter().next() {
                Some(t) if tops.len() == 1 && files.contains_key(&format!("{t}/plugin.json")) => format!("{t}/"),
                _ => return Err("plugin.json is missing from the package.".into()),
            };
            files = files.into_iter().map(|(k, v)| (k[prefix.len()..].to_string(), v)).collect();
        }
        if files.len() > MAX_FILES {
            return Err(format!("The package has more than {MAX_FILES} files."));
        }
        for (name, data) in &files {
            let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
            if !EXTENSIONS.contains(&ext.as_str()) {
                return Err(format!("\"{name}\": only scripts, styles, text and images can be in a plugin."));
            }
            if TEXT.contains(&ext.as_str()) && std::str::from_utf8(data).is_err() {
                return Err(format!("\"{name}\" isn't UTF-8 text."));
            }
        }
        let manifest = Manifest::parse(&files["plugin.json"]).map_err(|e| e.to_string())?;
        let main = files.get(&manifest.main).ok_or_else(|| format!("The main file \"{}\" is missing.", manifest.main))?;
        if main.len() > MAX_MAIN_BYTES {
            return Err("The main file is larger than 1 MB.".into());
        }
        for w in &manifest.widgets {
            for f in std::iter::once(&w.html).chain(w.css.iter()).chain(w.js.iter()) {
                if !files.contains_key(f) {
                    return Err(format!("Widget \"{}\": \"{f}\" is missing.", w.id));
                }
            }
        }
        Ok(Package { manifest, files, sha256 })
    }

    pub fn main_code(&self) -> String {
        String::from_utf8_lossy(&self.files[&self.manifest.main]).into_owned()
    }

    pub fn text(&self, path: &str) -> Option<String> {
        self.files.get(path).map(|b| String::from_utf8_lossy(b).into_owned())
    }

    /// Writes the files into `dir` (replacing it).
    pub fn write_to(&self, dir: &Path) -> Result<(), String> {
        let tmp = dir.with_extension("installing");
        let _ = std::fs::remove_dir_all(&tmp);
        for (name, data) in &self.files {
            debug_assert!(valid_path(name));
            let out = tmp.join(name);
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            std::fs::write(&out, data).map_err(|e| e.to_string())?;
        }
        let _ = std::fs::remove_dir_all(dir);
        std::fs::rename(&tmp, dir).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, data) in entries {
            w.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    const MANIFEST: &[u8] = br#"{"id":"com.t.p","name":"P","version":"1.0.0","widgets":[{"id":"w","name":"W","html":"w/index.html"}]}"#;

    #[test]
    fn reads_packages() {
        let p = Package::from_zip(&zip(&[("plugin.json", MANIFEST), ("main.js", b"rogue.log(1)"), ("w/index.html", b"<b>hi</b>")])).unwrap();
        assert_eq!(p.manifest.id, "com.t.p");
        assert_eq!(p.main_code(), "rogue.log(1)");
        assert_eq!(p.sha256.len(), 64);
        // Everything inside one folder works too (what "compress folder" makes).
        let p = Package::from_zip(&zip(&[("dice/plugin.json", MANIFEST), ("dice/main.js", b"1"), ("dice/w/index.html", b"x"), ("__MACOSX/dice/._main.js", b"junk")])).unwrap();
        assert!(p.files.contains_key("main.js") && p.files.contains_key("w/index.html"));
    }

    #[test]
    fn refuses_bad_packages() {
        let err = |e: &[(&str, &[u8])]| Package::from_zip(&zip(e)).unwrap_err();
        assert!(err(&[("main.js", b"1")]).contains("plugin.json is missing"));
        assert!(err(&[("plugin.json", MANIFEST), ("w/index.html", b"x")]).contains("main file"));
        assert!(err(&[("plugin.json", MANIFEST), ("main.js", b"1")]).contains("is missing"), "widget files");
        assert!(err(&[("plugin.json", MANIFEST), ("main.js", b"1"), ("w/index.html", b"x"), ("tool.exe", b"MZ")]).contains("only scripts"));
        assert!(err(&[("plugin.json", MANIFEST), ("main.js", b"1"), ("w/index.html", b"x"), ("../../escape.js", b"1")]).contains("safe path"));
        assert!(err(&[("plugin.json", MANIFEST), ("main.js", &[0xff, 0xfe]), ("w/index.html", b"x")]).contains("UTF-8"));
        assert!(Package::from_zip(b"not a zip").unwrap_err().contains("isn't a plugin package"));
        let big = vec![b'a'; MAX_MAIN_BYTES + 1];
        assert!(err(&[("plugin.json", MANIFEST), ("main.js", &big), ("w/index.html", b"x")]).contains("larger than 1 MB"));
    }

    #[test]
    fn folders_and_writing() {
        let dir = std::env::temp_dir().join(format!("rogue-plugin-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src/w")).unwrap();
        std::fs::write(dir.join("src/plugin.json"), MANIFEST).unwrap();
        std::fs::write(dir.join("src/main.js"), "1").unwrap();
        std::fs::write(dir.join("src/w/index.html"), "x").unwrap();
        let a = Package::read(&dir.join("src")).unwrap();
        let b = Package::read(&dir.join("src")).unwrap();
        assert_eq!(a.sha256, b.sha256, "stable hash for folders");
        a.write_to(&dir.join("installed")).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("installed/w/index.html")).unwrap(), "x");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
