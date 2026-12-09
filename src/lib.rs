#![forbid(unsafe_code)]
//! dpkg-distaddfile library — `debian/files` dist-file list management,
//! mirroring Dpkg::Dist::Files + the dpkg-distaddfile front-end:
//! `<filename> <section> <priority> [attr=val…]` lines sorted by
//! filename, two filename patterns (underscored artifact vs raw
//! charset), duplicate-entry warnings keeping the first record,
//! attrs sorted by key, atomic `.new`+rename writes, and the
//! `debian/control` lock-file requirement.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

/// Program name used in diagnostics.
pub const PROG: &str = "dpkg-distaddfile";

/// One parsed dist-file entry.
#[derive(Debug, Clone, Default)]
pub struct DistFile {
    /// Full filename as listed.
    pub filename: String,
    /// Section (e.g. admin, devel, doc).
    pub section: String,
    /// Priority (e.g. optional, required).
    pub priority: String,
    /// Optional `key=value` attributes, output sorted by key.
    pub attrs: BTreeMap<String, String>,
}

/// Parse a filename into artifact fields, replicating
/// `Dpkg::Dist::Files::parse_filename`: the underscored
/// `<name>_<version>_<arch>.<type>` pattern (lowercase name chars)
/// or the raw allowed-charset fallback. Returns None when neither
/// pattern matches the whole string.
pub fn parse_filename(fn_: &str) -> Option<DistFile> {
    // Pattern 1: ^([-+:.0-9a-z]+)_([^_]+)_([-\w]+)\.([a-z0-9.]+)$
    if let Some(f) = parse_artifact(fn_) {
        return Some(f);
    }
    // Pattern 2: ^[-+:.,_0-9a-zA-Z~]+$
    if !fn_.is_empty()
        && fn_
            .chars()
            .all(|c| matches!(c, '-' | '+' | ':' | '.' | ',' | '_' | '0'..='9' | 'a'..='z' | 'A'..='Z' | '~'))
    {
        return Some(DistFile {
            filename: fn_.to_string(),
            ..Default::default()
        });
    }
    None
}

fn parse_artifact(fn_: &str) -> Option<DistFile> {
    // name: [-+:.0-9a-z]+  version: [^_]+  arch: [-\w]+  type: [a-z0-9.]+
    // Split on '_' — need exactly name_ver_arch.type where arch.type
    // has no '_' and name has no '_' either; version may not contain '_'.
    let parts: Vec<&str> = fn_.split('_').collect();
    if parts.len() != 3 {
        return None;
    }
    let (name, version, arch_type) = (parts[0], parts[1], parts[2]);
    if name.is_empty()
        || !name.chars().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '+' | ':' | '.')
        })
    {
        return None;
    }
    if version.is_empty() {
        return None;
    }
    // arch_type = arch '.' type — arch [-\w]+ (word chars + dash),
    // type [a-z0-9.]+ ; the LAST '.' separates? Regex is greedy:
    // arch `[-\w]+` can't contain '.', type `[a-z0-9.]+` can.
    // `arch.type` — find first '.'? arch has no '.', so split at first '.'.
    let dot = arch_type.find('.')?;
    let (arch, ptype) = (&arch_type[..dot], &arch_type[dot + 1..]);
    if arch.is_empty()
        || !arch
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return None;
    }
    if ptype.is_empty()
        || !ptype
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.')
    {
        return None;
    }
    // version `[^_]+` — anything non-underscore (already guaranteed by split)
    Some(DistFile {
        filename: fn_.to_string(),
        ..Default::default()
    })
}

/// The files database: filename → entry, emitted sorted by filename.
#[derive(Debug, Default)]
pub struct DistFiles {
    pub files: BTreeMap<String, DistFile>,
}

impl DistFiles {
    pub fn new() -> Self {
        Self::default()
    }

    /// Parse `debian/files`-format text. Returns (db, warnings).
    /// Badly formed lines/names are fatal errors (die semantics).
    /// Grammar (Perl): `^(\S+) (\S+) (\S+)((?:\s+[0-9a-z-]+=\S+)*)$`
    /// — exactly one literal space between the first three fields,
    /// whitespace runs before each `key=value` attribute.
    pub fn parse(text: &str) -> Result<(Self, Vec<String>), String> {
        let mut db = Self::new();
        let mut warnings = Vec::new();
        for (idx, line) in text.lines().enumerate() {
            let lineno = idx + 1;
            let bytes = line.as_bytes();
            let is_ws = |b: u8| matches!(b, b' ' | b'\t' | 0x0b | 0x0c | b'\r');
            let is_nonws = |b: u8| !is_ws(b);

            // \S+ field reader: returns (start, end) of the run.
            fn field(
                s: &[u8],
                pos: &mut usize,
                nonws: impl Fn(u8) -> bool,
            ) -> Option<(usize, usize)> {
                let start = *pos;
                while *pos < s.len() && nonws(s[*pos]) {
                    *pos += 1;
                }
                if *pos == start {
                    None
                } else {
                    Some((start, *pos))
                }
            }

            let mut pos = 0usize;
            let bad = || format!("badly formed line in files list file, line {lineno}");
            let (fs, fe) = field(bytes, &mut pos, is_nonws).ok_or_else(bad)?;
            let fname = &line[fs..fe];
            // Exactly one literal space.
            if pos >= bytes.len() || bytes[pos] != b' ' {
                return Err(bad());
            }
            pos += 1;
            let (ss, se) = field(bytes, &mut pos, is_nonws).ok_or_else(bad)?;
            let section = &line[ss..se];
            if pos >= bytes.len() || bytes[pos] != b' ' {
                return Err(bad());
            }
            pos += 1;
            let (ps, pe) = field(bytes, &mut pos, is_nonws).ok_or_else(bad)?;
            let priority = &line[ps..pe];

            // Attributes: (\s+[0-9a-z-]+=\S+)* then end of line.
            let mut attrs = BTreeMap::new();
            loop {
                // \s+ run
                let ws_start = pos;
                while pos < bytes.len() && is_ws(bytes[pos]) {
                    pos += 1;
                }
                if pos == ws_start {
                    break; // no whitespace → attrs done; must be EOL
                }
                // key [0-9a-z-]+
                let ks = pos;
                while pos < bytes.len()
                    && (bytes[pos].is_ascii_lowercase()
                        || bytes[pos].is_ascii_digit()
                        || bytes[pos] == b'-')
                {
                    pos += 1;
                }
                let ke = pos;
                if ke == ks || pos >= bytes.len() || bytes[pos] != b'=' {
                    return Err(bad());
                }
                pos += 1; // '='
                          // value \S+
                let (vs, ve) = field(bytes, &mut pos, is_nonws).ok_or_else(bad)?;
                attrs.insert(line[ks..ke].to_string(), line[vs..ve].to_string());
            }
            if pos != bytes.len() {
                return Err(bad());
            }

            let Some(mut file) = parse_filename(fname) else {
                return Err(format!(
                    "badly formed file name in files list file, line {lineno}"
                ));
            };
            file.section = section.to_string();
            file.priority = priority.to_string();
            file.attrs = attrs;
            if db.files.contains_key(fname) {
                warnings.push(format!(
                    "duplicate files list entry for file {fname} (line {lineno})"
                ));
            } else {
                db.files.insert(fname.to_string(), file);
            }
        }
        Ok((db, warnings))
    }

    /// Add/replace an entry; filename must parse.
    pub fn add_file(
        &mut self,
        filename: &str,
        section: &str,
        priority: &str,
    ) -> Result<(), String> {
        let Some(mut file) = parse_filename(filename) else {
            return Err(format!("invalid filename {filename}"));
        };
        file.section = section.to_string();
        file.priority = priority.to_string();
        self.files.insert(filename.to_string(), file);
        Ok(())
    }

    /// Serialized form: sorted by filename, attrs sorted by key.
    pub fn render(&self) -> String {
        let mut out = String::new();
        for (fname, f) in &self.files {
            out.push_str(fname);
            out.push(' ');
            out.push_str(&f.section);
            out.push(' ');
            out.push_str(&f.priority);
            for (k, v) in &f.attrs {
                out.push_str(&format!(" {k}={v}"));
            }
            out.push('\n');
        }
        out
    }
}

/// strerror(3)-style message: Rust's io::Error Display appends
/// " (os error N)" which the reference (Perl `$!`) does not print.
pub fn strerror(e: &std::io::Error) -> String {
    let s = e.to_string();
    match s.rfind(" (os error ") {
        Some(i) if s.ends_with(')') => s[..i].to_string(),
        _ => s,
    }
}

/// Diagnostics produced while running.
#[derive(Debug)]
pub enum Event {
    /// `warning:` on stderr.
    Warning(String),
    /// `error:` on stderr (die/syserr/usageerr all share the prefix;
    /// usageerr adds the help hint and exits 2).
    Error { msg: String, usage_hint: bool },
}

/// Run the whole operation: lock debian/control, load list, add,
/// atomic save. Returns events + exit code.
/// `fileslistfile` is the -f target (default "debian/files").
pub fn run(
    fileslistfile: &str,
    filename: &str,
    section: &str,
    priority: &str,
) -> (Vec<Event>, i32) {
    let mut events = Vec::new();

    // Whitespace validation happens before any file access.
    if [filename, section, priority]
        .iter()
        .any(|s| s.chars().any(|c| c.is_whitespace()))
    {
        events.push(Event::Error {
            msg: "filename, section and priority may contain no whitespace".into(),
            usage_hint: false,
        });
        return (events, 25);
    }

    // Lock debian/control (O_WRONLY — must exist and be writable).
    let lockpath = Path::new("debian/control");
    let lockfile = match OpenOptions::new().write(true).open(lockpath) {
        Ok(f) => f,
        Err(e) => {
            events.push(Event::Error {
                msg: format!("cannot write debian/control: {}", strerror(&e)),
                usage_hint: false,
            });
            return (events, 25);
        }
    };
    // Best-effort exclusive lock (flock); failure is non-fatal here.
    let _ = lockfile.lock();

    // Load existing list if present.
    let mut db = DistFiles::new();
    let listpath = Path::new(fileslistfile);
    if listpath.exists() {
        match fs::read_to_string(listpath) {
            Ok(text) => match DistFiles::parse(&text) {
                Ok((parsed, warnings)) => {
                    db = parsed;
                    for w in warnings {
                        events.push(Event::Warning(w));
                    }
                }
                Err(msg) => {
                    events.push(Event::Error {
                        msg,
                        usage_hint: false,
                    });
                    return (events, 25);
                }
            },
            Err(e) => {
                events.push(Event::Error {
                    msg: format!("cannot read {fileslistfile}: {}", strerror(&e)),
                    usage_hint: false,
                });
                return (events, 25);
            }
        }
    }

    if let Err(msg) = db.add_file(filename, section, priority) {
        events.push(Event::Error {
            msg,
            usage_hint: false,
        });
        return (events, 25);
    }

    // Atomic save: write "<list>.new" then rename over the target.
    let newpath = format!("{fileslistfile}.new");
    let write_result =
        fs::File::create(&newpath).and_then(|mut f| f.write_all(db.render().as_bytes()));
    if let Err(e) = write_result {
        events.push(Event::Error {
            msg: format!("cannot write {newpath}: {}", strerror(&e)),
            usage_hint: false,
        });
        return (events, 25);
    }
    if let Err(e) = fs::rename(&newpath, fileslistfile) {
        events.push(Event::Error {
            msg: format!("install new files list file: {}", strerror(&e)),
            usage_hint: false,
        });
        return (events, 25);
    }

    (events, 0)
}

/// Render events to their streams.
pub fn render(events: &[Event]) {
    for e in events {
        match e {
            Event::Warning(m) => eprintln!("{PROG}: warning: {m}"),
            Event::Error { msg, usage_hint } => {
                eprintln!("{PROG}: error: {msg}");
                if *usage_hint {
                    eprintln!();
                    eprintln!("Use --help for program usage information.");
                }
            }
        }
    }
}
