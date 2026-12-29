//! rustbrowse: a tiny text-mode web browser with a built-in ad and tracker
//! filter.
//!
//! Pages are fetched with curl (so TLS is handled by a tool that already does
//! it well), then read and rendered here: text only, links numbered, ad blocks
//! and tracking hosts thrown away before they reach your eyes.

mod html;

use std::env;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::{Command, ExitCode};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const USAGE: &str = "\
rustbrowse - a tiny text-mode web browser with an ad filter

USAGE:
    rustbrowse [OPTIONS] <URL>

ARGS:
    <URL>    Where to start

OPTIONS:
    -d, --dump           Print the page once and exit
    -b, --block <FILE>   Extra hosts to block, one per line
    -h, --help           Print this help
    -V, --version        Print the version
";

/// Hosts that serve ads or track you, blocked before any request is made.
const BLOCKED: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "adservice.google.com",
    "ads.pubmatic.com",
    "amazon-adsystem.com",
    "taboola.com",
    "outbrain.com",
    "criteo.com",
    "scorecardresearch.com",
    "quantserve.com",
    "adnxs.com",
    "hotjar.com",
    "google-analytics.com",
    "googletagmanager.com",
    "facebook.net",
    "adroll.com",
    "moatads.com",
];

struct Options {
    start: String,
    dump: bool,
    block_file: Option<PathBuf>,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        print!("{USAGE}");
        return Ok(());
    }
    if args.iter().any(|arg| arg == "-V" || arg == "--version") {
        println!("rustbrowse {VERSION}");
        return Ok(());
    }

    let mut options = Options {
        start: String::new(),
        dump: false,
        block_file: None,
    };
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "-d" | "--dump" => options.dump = true,
            "-b" | "--block" => {
                index += 1;
                if let Some(path) = args.get(index) {
                    options.block_file = Some(PathBuf::from(path));
                }
            }
            other if other.starts_with('-') => return Err(format!("unknown option: {other}\n\n{USAGE}")),
            other => options.start = normalise_url(other),
        }
        index += 1;
    }

    if options.start.is_empty() {
        return Err(format!("give me a URL\n\n{USAGE}"));
    }

    let extra = match &options.block_file {
        Some(path) => std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read the block list: {e}"))?
            .lines()
            .map(|line| line.trim().to_lowercase())
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect::<Vec<String>>(),
        None => Vec::new(),
    };

    if options.dump {
        let (html, url) = load(&options.start, &extra)?;
        print_page(&html::render(&html, &url), &url);
        return Ok(());
    }

    browse(&options.start, &extra)
}

fn browse(start: &str, extra: &[String]) -> Result<(), String> {
    let mut history: Vec<String> = Vec::new();
    let mut current = start.to_string();
    let stdin = io::stdin();

    loop {
        let (html, url) = match load(&current, extra) {
            Ok(result) => result,
            Err(message) => {
                println!("\n{message}\n");
                if history.is_empty() {
                    return Ok(());
                }
                current = history.pop().unwrap();
                continue;
            }
        };

        let page = html::render(&html, &url);
        print_page(&page, &url);
        history.push(url.clone());

        print!("\n{}> ", history.len());
        io::stdout().flush().map_err(|e| e.to_string())?;

        let mut line = String::new();
        if stdin.lock().read_line(&mut line).map_err(|e| e.to_string())? == 0 {
            println!();
            return Ok(());
        }
        let command = line.trim();

        if command.is_empty() {
            continue;
        }
        if command == "q" || command == "quit" {
            return Ok(());
        }
        if command == "b" || command == "back" {
            history.pop();
            if let Some(previous) = history.pop() {
                current = previous;
            }
            continue;
        }
        if command == "r" {
            continue;
        }
        if let Ok(number) = command.parse::<usize>() {
            if let Some(link) = page.links.get(number.saturating_sub(1)) {
                current = link.href.clone();
                continue;
            }
            println!("there is no link {number}");
            continue;
        }
        current = normalise_url(command);
    }
}

fn load(url: &str, extra: &[String]) -> Result<(String, String), String> {
    if let Some(host) = host_of(url) {
        if is_blocked(&host, extra) {
            return Err(format!("blocked by the ad filter: {host}"));
        }
    }
    fetch(url)
}

fn fetch(url: &str) -> Result<(String, String), String> {
    let output = Command::new("curl")
        .args([
            "-sL",
            "--max-time",
            "25",
            "--compressed",
            "-A",
            "rustbrowse/0.1 (text browser; +https://github.com/auxdev2/rustbrowse)",
            "-w",
            "\n@@URL@@%{url_effective}",
            url,
        ])
        .output()
        .map_err(|e| format!("cannot run curl: {e}"))?;

    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        return Err(format!("could not load {url}: {}", reason.trim()));
    }

    let body = String::from_utf8_lossy(&output.stdout).to_string();
    let marker = "\n@@URL@@";
    match body.rfind(marker) {
        Some(position) => Ok((
            body[..position].to_string(),
            body[position + marker.len()..].trim().to_string(),
        )),
        None => Ok((body, url.to_string())),
    }
}

fn print_page(page: &html::Page, url: &str) {
    let width = 72;
    let rule = "-".repeat(width);
    println!("\n{rule}");
    if !page.title.is_empty() {
        println!("{}", page.title);
    }
    println!("{url}");
    if page.removed > 0 {
        println!(
            "ad filter: {} block{} removed",
            page.removed,
            if page.removed == 1 { "" } else { "s" }
        );
    }
    println!("{rule}\n");
    println!("{}", page.text);
    if !page.links.is_empty() {
        println!("\nLinks");
        for (index, link) in page.links.iter().enumerate() {
            let label = if link.label.is_empty() {
                link.href.clone()
            } else {
                format!("{} -> {}", link.label, link.href)
            };
            println!("  {:>3}. {}", index + 1, label);
        }
    }
}

fn is_blocked(host: &str, extra: &[String]) -> bool {
    let host = host.to_lowercase();
    BLOCKED
        .iter()
        .map(|entry| entry.to_string())
        .chain(extra.iter().cloned())
        .any(|entry| host == entry || host.ends_with(&format!(".{entry}")))
}

fn host_of(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = &rest[..end];
    let host = host.rsplit('@').next().unwrap_or(host);
    let host = host.split(':').next().unwrap_or(host);
    Some(host.to_lowercase())
}

fn normalise_url(value: &str) -> String {
    let value = value.trim();
    if value.starts_with("http://") || value.starts_with("https://") {
        value.to_string()
    } else {
        format!("https://{value}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_are_read_out_of_urls() {
        assert_eq!(host_of("https://example.com/a/b").as_deref(), Some("example.com"));
        assert_eq!(host_of("http://user@example.com:8080/x").as_deref(), Some("example.com"));
        assert_eq!(host_of("not a url"), None);
    }

    #[test]
    fn ad_hosts_are_blocked_and_their_subdomains_too() {
        let none: Vec<String> = Vec::new();
        assert!(is_blocked("doubleclick.net", &none));
        assert!(is_blocked("ads.doubleclick.net", &none));
        assert!(!is_blocked("example.com", &none));
        assert!(!is_blocked("notdoubleclick.net", &none));
    }

    #[test]
    fn the_block_file_adds_hosts() {
        let extra = vec!["tracker.example".to_string()];
        assert!(is_blocked("cdn.tracker.example", &extra));
    }

    #[test]
    fn urls_without_a_scheme_get_https() {
        assert_eq!(normalise_url("example.com"), "https://example.com");
        assert_eq!(normalise_url("http://example.com"), "http://example.com");
    }
}
