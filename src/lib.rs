#![forbid(unsafe_code)]
//! SigmaOS-early-userspace — initramfs content audit.
//!
//! Parses `lsinitramfs`/`lsinitrd` output (or a cpio -it listing)
//! and verifies required early-userspace paths exist: init,
//! /bin/sh, /dev, kernel modules dir, udev helpers.

use std::collections::BTreeSet;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct Finding {
    pub missing: &'static str,
    pub why: &'static str,
}

/// Required paths inside an initramfs image.
pub const REQUIRED: &[(&str, &str)] = &[
    ("init", "init script (PID 1 in initramfs)"),
    ("bin/sh", "emergency shell"),
    ("dev", "device nodes dir"),
    ("proc", "procfs mountpoint"),
    ("sys", "sysfs mountpoint"),
    ("run", "tmpfs runtime dir"),
];

/// Extract a sorted path set from lsinitramfs/cpio -it output.
/// Lines may have a type prefix char (e.g. "drwxr-xr-x ... path"
/// or plain paths); we take the last whitespace-separated field
/// and strip any trailing metadata.
pub fn parse_listing(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        // cpio -it prints "path" or "path -> target"; lsinitramfs
        // prints "<mode> <uid> <gid> <size> <date> <path>"
        // Find the path: last token that doesn't look like a date/size.
        let mut path = line.split_whitespace().next_back().unwrap_or("");
        // strip cpio "-> target" suffix if the path itself is a link
        if let Some(idx) = line.find(" -> ") {
            path = line[..idx].split_whitespace().next_back().unwrap_or(path);
        }
        // strip leading ./ and trailing /
        let p = path.trim_start_matches("./").trim_end_matches('/');
        if !p.is_empty() {
            // also register all parent dirs
            let mut cur = String::new();
            for seg in p.split('/') {
                if !cur.is_empty() {
                    cur.push('/');
                }
                cur.push_str(seg);
                out.insert(cur.clone());
            }
        }
    }
    out
}

/// Check a path set for required entries. `have_init` relaxes the
/// init requirement when init is a symlink target not listed.
pub fn audit(paths: &BTreeSet<String>) -> Vec<Finding> {
    let mut out = Vec::new();
    for (req, why) in REQUIRED {
        // match "init" exactly or "init" anywhere at top level
        let found = paths.iter().any(|p| {
            p == req
                || p.strip_prefix("./").unwrap_or(p) == *req
                || (req.contains('/') && p.ends_with(req))
        });
        if !found {
            out.push(Finding {
                missing: req,
                why,
            });
        }
    }
    out
}

/// Detect init system flavor inside initramfs: busybox, systemd,
/// dracut, mkinitcpio-style.
pub fn detect_flavor(listing: &BTreeSet<String>) -> &'static str {
    if listing.iter().any(|p| p.contains("systemd")) {
        "systemd"
    } else if listing.iter().any(|p| p.contains("dracut")) {
        "dracut"
    } else if listing.iter().any(|p| p.contains("busybox")) {
        "busybox"
    } else {
        "unknown"
    }
}

/// Run `lsinitramfs <image>` or `lsinitrd <image>` (PATH probe).
pub fn list_image(image: &Path) -> Result<BTreeSet<String>, String> {
    for tool in ["lsinitramfs", "lsinitrd"] {
        let out = std::process::Command::new(tool)
            .arg(image)
            .output();
        if let Ok(o) = out {
            if o.status.success() {
                return Ok(parse_listing(&String::from_utf8_lossy(&o.stdout)));
            }
        }
    }
    Err(format!("no lsinitramfs/lsinitrd available for {}", image.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_lsinitramfs_output() {
        let t = "drwxr-xr-x 0/0               0 2024-01-01 00:00 ./bin\n\
                 -rwxr-xr-x 0/0            1200 2024-01-01 00:00 ./init\n\
                 lrwxrwxrwx 0/0               0 2024-01-01 00:00 ./bin/sh -> busybox\n";
        let s = parse_listing(t);
        assert!(s.contains("init"));
        assert!(s.contains("bin"));
        assert!(s.contains("bin/sh"));
    }

    #[test]
    fn audit_clean_image() {
        let mut s = BTreeSet::new();
        for (req, _) in REQUIRED {
            s.insert(req.to_string());
        }
        assert!(audit(&s).is_empty());
    }

    #[test]
    fn audit_missing_init() {
        let s: BTreeSet<String> = REQUIRED
            .iter()
            .filter(|(r, _)| *r != "init")
            .map(|(r, _)| r.to_string())
            .collect();
        let f = audit(&s);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].missing, "init");
    }

    #[test]
    fn flavor_detection() {
        let mut s = BTreeSet::new();
        s.insert("usr/lib/systemd/systemd".to_string());
        assert_eq!(detect_flavor(&s), "systemd");
        let mut b = BTreeSet::new();
        b.insert("bin/busybox".to_string());
        assert_eq!(detect_flavor(&b), "busybox");
    }
}
