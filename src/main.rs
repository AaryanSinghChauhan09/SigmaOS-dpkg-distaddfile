//! dpkg-distaddfile CLI — drop-in compatible with the reference tool.

use sigmaos_dpkg_distaddfile as df;
use std::process::ExitCode;

const USAGE: &str = "Usage: dpkg-distaddfile [<option>…] <filename> <section> <priority>

Options:
  -f<files-list-file>      write files here instead of debian/files.
  -?, --help               show this help message.
      --version            show the version.
";

const VERSION: &str = "Debian dpkg-distaddfile version 1.22.6.

This is free software; see the GNU General Public License version 2 or
later for copying conditions. There is NO warranty.
";

fn usage_err(msg: &str) -> ExitCode {
    eprintln!("{}: error: {msg}", df::PROG);
    eprintln!();
    eprintln!("Use --help for program usage information.");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut fileslistfile = "debian/files".to_string();
    let mut i = 0;

    // Options are consumed only while the first remaining arg starts
    // with '-'; the first non-option stops option processing.
    while i < args.len() && args[i].starts_with('-') {
        let a = args[i].as_str();
        if let Some(rest) = a.strip_prefix("-f") {
            // -f takes an ATTACHED value only (may be empty).
            fileslistfile = rest.to_string();
        } else if a == "-?" || a == "--help" {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        } else if a == "--version" {
            print!("{VERSION}");
            return ExitCode::SUCCESS;
        } else if a == "--" {
            i += 1;
            break;
        } else {
            return usage_err(&format!("unknown option '{a}'"));
        }
        i += 1;
    }

    let operands = &args[i..];
    if operands.len() != 3 {
        return usage_err("need exactly a filename, section and priority");
    }

    let (events, code) = df::run(&fileslistfile, &operands[0], &operands[1], &operands[2]);
    df::render(&events);
    ExitCode::from(code as u8)
}
