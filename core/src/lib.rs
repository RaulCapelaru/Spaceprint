//! Spaceprint core: parallel directory scanner + squarified treemap layout.
use rayon::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Live counters, updated by the scanner threads.
#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub dirs: AtomicU64,
    pub bytes: AtomicU64,
}

#[derive(Debug, Clone)]
pub struct Node {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub is_dir: bool,
    pub children: Vec<Node>,
    /// Number of files below (1 for a file).
    pub files: u64,
    /// Number of sub-folders below (0 for a file).
    pub dirs: u64,
    /// Last modified, seconds since Unix epoch (newest item for folders; 0 = unknown).
    pub modified: u64,
}

impl Node {
    pub fn leaf(name: &str, path: &Path, size: u64, modified: u64) -> Node {
        Node { name: name.into(), path: path.into(), size, is_dir: false, children: vec![], files: 1, dirs: 0, modified }
    }
}

fn mtime_secs(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

/// Scan a directory recursively in parallel. Symlinks are not followed.
pub fn scan(path: &Path) -> Node {
    scan_with_progress(path, &Progress::default())
}

pub fn scan_with_progress(path: &Path, prog: &Progress) -> Node {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let empty = |is_dir: bool| Node {
        name: name.clone(),
        path: path.into(),
        size: 0,
        is_dir,
        children: vec![],
        files: 0,
        dirs: 0,
        modified: 0,
    };
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(_) => return empty(false),
    };
    if meta.file_type().is_symlink() {
        return empty(false);
    }
    if !meta.is_dir() {
        prog.files.fetch_add(1, Ordering::Relaxed);
        prog.bytes.fetch_add(meta.len(), Ordering::Relaxed);
        return Node::leaf(&name, path, meta.len(), mtime_secs(&meta));
    }
    prog.dirs.fetch_add(1, Ordering::Relaxed);
    let entries: Vec<PathBuf> = match fs::read_dir(path) {
        Ok(rd) => rd.filter_map(|e| e.ok().map(|e| e.path())).collect(),
        Err(_) => vec![],
    };
    let mut children: Vec<Node> = entries.par_iter().map(|p| scan_with_progress(p, prog)).collect();
    children.sort_by(|a, b| b.size.cmp(&a.size));
    let size = children.iter().map(|c| c.size).sum();
    let files = children.iter().map(|c| c.files).sum();
    let dirs = children.iter().map(|c| c.dirs + c.is_dir as u64).sum();
    let modified = children.iter().map(|c| c.modified).max().unwrap_or(0).max(mtime_secs(&meta));
    Node { name, path: path.into(), size, is_dir: true, children, files, dirs, modified }
}

/// File-type categories used for coloring and statistics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    Video,
    Audio,
    Images,
    Documents,
    Archives,
    DiskImages,
    Applications,
    Code,
    Other,
}

impl Category {
    pub const ALL: [Category; 9] = [
        Category::Video,
        Category::Audio,
        Category::Images,
        Category::Documents,
        Category::Archives,
        Category::DiskImages,
        Category::Applications,
        Category::Code,
        Category::Other,
    ];
    pub fn index(self) -> usize {
        self as usize
    }
}

pub fn category_of(name: &str) -> Category {
    let ext = match name.rsplit_once('.') {
        Some((_, e)) => e.to_ascii_lowercase(),
        None => return Category::Other,
    };
    match ext.as_str() {
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" | "flv" | "m4v" | "ts" | "mpg" => Category::Video,
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" | "opus" => Category::Audio,
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "psd" | "svg" | "ico" | "heic" | "raw" => Category::Images,
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "odt" | "rtf" | "csv" | "md" => Category::Documents,
        "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "bz2" | "zst" | "cab" => Category::Archives,
        "iso" | "img" | "vmdk" | "vhd" | "vhdx" | "vdi" | "vmem" | "wim" | "esd" | "qcow2" => Category::DiskImages,
        "exe" | "dll" | "msi" | "sys" | "so" | "dylib" | "appx" | "msix" | "bin" => Category::Applications,
        "rs" | "c" | "cpp" | "h" | "cs" | "py" | "js" | "html" | "css" | "json" | "xml" | "php" | "java" | "toml" | "ps1" | "bat" | "sh" | "xaml" => Category::Code,
        _ => Category::Other,
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CatStat {
    pub size: u64,
    pub count: u64,
}

/// Totals per category for everything below (and including) `n`.
pub fn by_category(n: &Node) -> [CatStat; 9] {
    fn walk(n: &Node, out: &mut [CatStat; 9]) {
        if n.is_dir {
            for c in &n.children {
                walk(c, out);
            }
        } else {
            let i = category_of(&n.name).index();
            out[i].size += n.size;
            out[i].count += 1;
        }
    }
    let mut out = [CatStat::default(); 9];
    walk(n, &mut out);
    out
}

/// Find a node by its full path.
pub fn find<'a>(n: &'a Node, p: &Path) -> Option<&'a Node> {
    if n.path == p {
        return Some(n);
    }
    for c in &n.children {
        if p.starts_with(&c.path) {
            return find(c, p);
        }
    }
    None
}

/// Remove a node from the tree and fix ancestor sizes. Returns removed size.
pub fn remove_path(n: &mut Node, p: &Path) -> Option<u64> {
    if let Some(i) = n.children.iter().position(|c| c.path == p) {
        let c = n.children.remove(i);
        n.size = n.size.saturating_sub(c.size);
        return Some(c.size);
    }
    for c in n.children.iter_mut() {
        if p.starts_with(&c.path) {
            let s = remove_path(c, p)?;
            n.size = n.size.saturating_sub(s);
            return Some(s);
        }
    }
    None
}

/// Largest files (want_dirs=false) or folders (want_dirs=true) under root.
pub fn largest(root: &Node, n: usize, want_dirs: bool) -> Vec<(PathBuf, u64)> {
    fn walk(x: &Node, root: &Path, want_dirs: bool, v: &mut Vec<(PathBuf, u64)>) {
        if x.is_dir == want_dirs && x.size > 0 && x.path != root {
            v.push((x.path.clone(), x.size));
        }
        for c in &x.children {
            walk(c, root, want_dirs, v);
        }
    }
    let mut v = Vec::new();
    walk(root, &root.path, want_dirs, &mut v);
    v.sort_by(|a, b| b.1.cmp(&a.1));
    v.truncate(n);
    v
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Squarified treemap (Bruls et al.). `sizes` must be sorted descending.
/// Returns one rect per size, in the same order.
pub fn squarify(sizes: &[u64], bounds: Rect) -> Vec<Rect> {
    let total: f64 = sizes.iter().map(|&s| s as f64).sum();
    let mut out = Vec::with_capacity(sizes.len());
    if total <= 0.0 || bounds.w <= 0.0 || bounds.h <= 0.0 {
        return vec![Rect { x: bounds.x, y: bounds.y, w: 0.0, h: 0.0 }; sizes.len()];
    }
    let area = (bounds.w * bounds.h) as f64;
    let scaled: Vec<f64> = sizes.iter().map(|&s| s as f64 / total * area).collect();
    let mut rem = bounds;
    let mut i = 0;
    while i < scaled.len() {
        let short = rem.w.min(rem.h) as f64;
        let mut j = i + 1;
        let mut row_sum = scaled[i];
        let mut best = worst(&scaled[i..j], row_sum, short);
        while j < scaled.len() {
            let ns = row_sum + scaled[j];
            let w = worst(&scaled[i..=j], ns, short);
            if w <= best {
                best = w;
                row_sum = ns;
                j += 1;
            } else {
                break;
            }
        }
        let thick = (row_sum / short) as f32;
        let horizontal = rem.w >= rem.h; // lay row along the short side
        let mut off = 0.0f32;
        for k in i..j {
            let len = if row_sum > 0.0 { (scaled[k] / row_sum * short) as f32 } else { 0.0 };
            out.push(if horizontal {
                Rect { x: rem.x, y: rem.y + off, w: thick, h: len }
            } else {
                Rect { x: rem.x + off, y: rem.y, w: len, h: thick }
            });
            off += len;
        }
        if horizontal {
            rem = Rect { x: rem.x + thick, y: rem.y, w: (rem.w - thick).max(0.0), h: rem.h };
        } else {
            rem = Rect { x: rem.x, y: rem.y + thick, w: rem.w, h: (rem.h - thick).max(0.0) };
        }
        i = j;
    }
    out
}

fn worst(row: &[f64], sum: f64, short: f64) -> f64 {
    let (mut mn, mut mx) = (f64::MAX, 0.0f64);
    for &a in row {
        mn = mn.min(a);
        mx = mx.max(a);
    }
    if mn <= 0.0 || sum <= 0.0 {
        return f64::MAX;
    }
    let s2 = short * short;
    (s2 * mx / (sum * sum)).max(sum * sum / (s2 * mn))
}

pub fn human_size(b: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{} B", b) } else { format!("{:.1} {}", v, U[i]) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squarify_areas_sum_to_bounds() {
        let b = Rect { x: 0.0, y: 0.0, w: 600.0, h: 400.0 };
        let r = squarify(&[600, 600, 400, 400, 200, 200, 100], b);
        let sum: f32 = r.iter().map(|r| r.w * r.h).sum();
        assert!((sum - 240000.0).abs() < 50.0, "sum={sum}");
        for x in &r {
            assert!(x.x >= -0.01 && x.y >= -0.01 && x.x + x.w <= 600.01 && x.y + x.h <= 400.01);
        }
    }

    #[test]
    fn scan_counts_sizes() {
        let d = std::env::temp_dir().join(format!("dm_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("a")).unwrap();
        fs::write(d.join("a/f1"), vec![0u8; 1000]).unwrap();
        fs::write(d.join("f2"), vec![0u8; 500]).unwrap();
        let n = scan(&d);
        assert_eq!(n.size, 1500);
        assert_eq!((n.files, n.dirs), (2, 1));
        assert!(n.modified > 0);
        assert_eq!(n.children[0].size, 1000);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn remove_and_largest() {
        let d = std::env::temp_dir().join(format!("dm_test2_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("a")).unwrap();
        fs::write(d.join("a/big"), vec![0u8; 2000]).unwrap();
        fs::write(d.join("small"), vec![0u8; 10]).unwrap();
        let prog = Progress::default();
        let mut n = scan_with_progress(&d, &prog);
        assert_eq!(prog.files.load(Ordering::Relaxed), 2);
        assert_eq!(largest(&n, 5, false)[0].1, 2000);
        assert_eq!(largest(&n, 5, true)[0].0, d.join("a"));
        assert_eq!(find(&n, &d.join("a/big")).unwrap().size, 2000);
        assert_eq!(remove_path(&mut n, &d.join("a/big")), Some(2000));
        assert_eq!(n.size, 10);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn categories() {
        assert_eq!(category_of("a.MP4"), Category::Video);
        assert_eq!(category_of("disk.vmdk"), Category::DiskImages);
        assert_eq!(category_of("noext"), Category::Other);
        let n = Node {
            name: "r".into(),
            path: "r".into(),
            size: 30,
            is_dir: true,
            files: 2,
            dirs: 0,
            modified: 0,
            children: vec![
                Node::leaf("a.mp4", Path::new("r/a.mp4"), 10, 0),
                Node::leaf("b.zip", Path::new("r/b.zip"), 20, 0),
            ],
        };
        let c = by_category(&n);
        assert_eq!(c[Category::Video.index()].size, 10);
        assert_eq!(c[Category::Archives.index()].count, 1);
    }

    #[test]
    fn human() {
        assert_eq!(human_size(1536), "1.5 KB");
    }
}
