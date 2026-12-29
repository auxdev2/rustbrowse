//! A small, forgiving HTML reader: it turns a page into readable text, a list
//! of links, and a count of the ad blocks it threw away.
//!
//! It is not a DOM. It walks the markup once, keeps a stack of the elements it
//! is skipping, and writes out the text in between. That is enough for a text
//! browser and it never chokes on broken markup.

pub struct Page {
    pub title: String,
    pub text: String,
    pub links: Vec<Link>,
    pub removed: usize,
}

pub struct Link {
    pub label: String,
    pub href: String,
}

/// Class and id tokens that mark an advertising or tracking block.
const AD_TOKENS: &[&str] = &[
    "ad", "ads", "adbox", "adslot", "adunit", "advert", "adverts", "advertisement",
    "advertising", "adsense", "adsbygoogle", "sponsor", "sponsored", "promo",
    "promoted", "banner", "dfp", "taboola", "outbrain", "partner", "newsletter",
    "cookie", "consent", "popup", "modal", "subscribe", "social",
];

/// Elements whose content is never readable text.
const SKIP_TAGS: &[&str] = &[
    "script", "style", "noscript", "svg", "iframe", "object", "embed", "template",
    "canvas", "video", "audio", "map", "math",
];

const BLOCK_TAGS: &[&str] = &[
    "p", "div", "br", "li", "tr", "h1", "h2", "h3", "h4", "h5", "h6", "section",
    "article", "header", "footer", "blockquote", "pre", "figure", "figcaption",
    "ul", "ol", "table", "hr", "main", "aside", "nav", "form", "dd", "dt",
];

pub fn render(html: &str, base: &str) -> Page {
    let mut out = String::new();
    let mut title = String::new();
    let mut links: Vec<Link> = Vec::new();
    let mut removed = 0usize;
    let mut skip: Vec<String> = Vec::new();
    let mut anchor: Option<(usize, String, usize)> = None;
    let mut in_title = false;
    let mut chars = html.char_indices().peekable();
    let bytes = html.as_bytes();

    while let Some((index, ch)) = chars.next() {
        if ch != '<' {
            if skip.is_empty() {
                if in_title {
                    title.push(ch);
                } else {
                    push_text(&mut out, ch);
                }
            }
            continue;
        }

        // Comments.
        if html[index..].starts_with("<!--") {
            if let Some(end) = html[index..].find("-->") {
                for _ in 0..end + 3 {
                    chars.next();
                }
            }
            continue;
        }

        let mut end = index + 1;
        let mut quote: Option<u8> = None;
        while end < bytes.len() {
            let byte = bytes[end];
            match quote {
                Some(q) => {
                    if byte == q {
                        quote = None;
                    }
                }
                None => {
                    if byte == b'"' || byte == b'\'' {
                        quote = Some(byte);
                    } else if byte == b'>' {
                        break;
                    }
                }
            }
            end += 1;
        }
        if end >= bytes.len() {
            break;
        }
        let raw = &html[index + 1..end];
        while let Some((position, _)) = chars.peek() {
            if *position <= end {
                chars.next();
            } else {
                break;
            }
        }

        let closing = raw.starts_with('/');
        let self_closing = raw.ends_with('/');
        let body = raw.trim_start_matches('/').trim_end_matches('/').trim();
        let name: String = body
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_lowercase();
        if name.is_empty() {
            continue;
        }
        let attributes = &body[name.len()..];

        if closing {
            if let Some(position) = skip.iter().rposition(|tag| *tag == name) {
                skip.truncate(position);
                if skip.is_empty() {
                    // A skipped ad block just ended.
                }
                continue;
            }
            if name == "title" {
                in_title = false;
            }
            if name == "a" {
                if let Some((_, href, start)) = anchor.take() {
                    let label = out[start..].trim().to_string();
                    links.push(Link { label, href });
                    out.push_str(&format!(" [{}] ", links.len()));
                }
            }
            if BLOCK_TAGS.contains(&name.as_str()) {
                push_newline(&mut out);
            }
            continue;
        }

        if !skip.is_empty() {
            if !self_closing && !is_void(&name) && name == *skip.last().unwrap() {
                skip.push(name);
            }
            continue;
        }

        if SKIP_TAGS.contains(&name.as_str()) {
            if !self_closing && !is_void(&name) {
                skip.push(name);
            }
            continue;
        }

        if is_ad_block(attributes) && !self_closing && !is_void(&name) {
            skip.push(name);
            removed += 1;
            continue;
        }

        if name == "title" && !self_closing {
            in_title = true;
            continue;
        }

        if name == "a" {
            if let Some(href) = attribute(attributes, "href") {
                let absolute = resolve(base, &href);
                if !absolute.is_empty() && !absolute.starts_with("javascript:") {
                    anchor = Some((0, absolute, out.len()));
                }
            }
        }

        if BLOCK_TAGS.contains(&name.as_str()) {
            push_newline(&mut out);
        }
    }

    Page {
        title: decode(title.trim()),
        text: tidy(&decode(&out)),
        links,
        removed,
    }
}

fn is_void(tag: &str) -> bool {
    matches!(
        tag,
        "br" | "img" | "input" | "meta" | "link" | "hr" | "area" | "base" | "col" | "source" | "track" | "wbr"
    )
}

fn is_ad_block(attributes: &str) -> bool {
    for key in ["class", "id"] {
        if let Some(value) = attribute(attributes, key) {
            for token in value.split(|c: char| !c.is_ascii_alphanumeric()) {
                let token = token.to_lowercase();
                if token.len() > 1 && AD_TOKENS.contains(&token.as_str()) {
                    return true;
                }
            }
        }
    }
    false
}

fn attribute(attributes: &str, name: &str) -> Option<String> {
    let lower = attributes.to_lowercase();
    let mut search = 0usize;
    while let Some(found) = lower[search..].find(name) {
        let start = search + found;
        let after = start + name.len();
        let boundary_before = start == 0
            || attributes[..start]
                .chars()
                .last()
                .map(|c| c.is_whitespace())
                .unwrap_or(true);
        let rest = lower[after..].trim_start();
        if boundary_before && rest.starts_with('=') {
            let rest_original = attributes[after..].trim_start();
            let value = rest_original[1..].trim_start();
            let value = value.trim_start_matches(['"', '\'']);
            let end = value
                .find(|c: char| c == '"' || c == '\'' || c.is_whitespace() || c == '>')
                .unwrap_or(value.len());
            return Some(value[..end].to_string());
        }
        search = after;
    }
    None
}

fn push_text(out: &mut String, ch: char) {
    if ch.is_whitespace() {
        if !out.ends_with(' ') && !out.ends_with('\n') {
            out.push(' ');
        }
    } else {
        out.push(ch);
    }
}

fn push_newline(out: &mut String) {
    while out.ends_with(' ') {
        out.pop();
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
}

fn tidy(text: &str) -> String {
    let mut result = String::new();
    let mut blank = 0;
    for line in text.lines() {
        let mut squeezed = String::with_capacity(line.len());
        let mut previous_space = false;
        for ch in line.trim().chars() {
            if ch == ' ' {
                if previous_space {
                    continue;
                }
                previous_space = true;
            } else {
                previous_space = false;
            }
            squeezed.push(ch);
        }
        let line = squeezed.trim();
        if line.is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        result.push_str(line);
        result.push('\n');
    }
    result.trim().to_string()
}

pub fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(position) = rest.find('&') {
        out.push_str(&rest[..position]);
        rest = &rest[position..];
        let end = rest.find(';').filter(|end| *end < 12);
        match end {
            Some(end) => {
                let entity = &rest[1..end];
                let decoded = match entity {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "nbsp" => Some(' '),
                    "mdash" => Some('-'),
                    "ndash" => Some('-'),
                    "hellip" => Some('.'),
                    "rsquo" | "lsquo" => Some('\''),
                    "ldquo" | "rdquo" => Some('"'),
                    _ => {
                        if let Some(number) = entity.strip_prefix('#') {
                            let code = if let Some(hex) = number.strip_prefix('x') {
                                u32::from_str_radix(hex, 16).ok()
                            } else {
                                number.parse::<u32>().ok()
                            };
                            code.and_then(char::from_u32)
                        } else {
                            None
                        }
                    }
                };
                match decoded {
                    Some(ch) => {
                        out.push(ch);
                        rest = &rest[end + 1..];
                    }
                    None => {
                        out.push('&');
                        rest = &rest[1..];
                    }
                }
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Turn a href into an absolute URL against the page it was found on.
pub fn resolve(base: &str, href: &str) -> String {
    let href = href.trim();
    if href.starts_with("http://") || href.starts_with("https://") {
        return href.to_string();
    }
    if href.starts_with("//") {
        let scheme = if base.starts_with("https") { "https:" } else { "http:" };
        return format!("{scheme}{href}");
    }
    if href.starts_with('#') || href.starts_with("mailto:") || href.starts_with("tel:") {
        return String::new();
    }
    let (scheme, rest) = match base.split_once("://") {
        Some(parts) => parts,
        None => return href.to_string(),
    };
    let host_end = rest.find('/').unwrap_or(rest.len());
    let host = &rest[..host_end];
    if href.starts_with('/') {
        return format!("{scheme}://{host}{href}");
    }
    let path = &rest[host_end..];
    let directory = match path.rfind('/') {
        Some(position) => &path[..=position],
        None => "/",
    };
    format!("{scheme}://{host}{directory}{href}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_title_and_the_text() {
        let page = render("<html><head><title>Hello</title></head><body><p>Some text</p></body></html>", "https://example.com/");
        assert_eq!(page.title, "Hello");
        assert!(page.text.contains("Some text"));
    }

    #[test]
    fn drops_scripts_and_styles() {
        let page = render("<style>body{color:red}</style><script>alert(1)</script><p>kept</p>", "https://example.com/");
        assert!(!page.text.contains("alert"));
        assert!(!page.text.contains("color"));
        assert!(page.text.contains("kept"));
    }

    #[test]
    fn drops_ad_blocks_and_counts_them() {
        let html = r#"<div class="ad-slot">buy this</div><div class="advert">and this</div><p>real text</p>"#;
        let page = render(html, "https://example.com/");
        assert_eq!(page.removed, 2);
        assert!(!page.text.contains("buy this"));
        assert!(page.text.contains("real text"));
    }

    #[test]
    fn keeps_words_that_only_look_like_ads() {
        let page = render(r#"<div class="header">title here</div><div class="reader">body</div>"#, "https://example.com/");
        assert_eq!(page.removed, 0);
        assert!(page.text.contains("title here"));
        assert!(page.text.contains("body"));
    }

    #[test]
    fn collects_links_absolutely() {
        let page = render(r#"<a href="/about">About</a> <a href="https://other.example/x">Out</a>"#, "https://example.com/page");
        assert_eq!(page.links.len(), 2);
        assert_eq!(page.links[0].href, "https://example.com/about");
        assert_eq!(page.links[1].href, "https://other.example/x");
    }

    #[test]
    fn resolves_relative_paths_against_the_directory() {
        assert_eq!(resolve("https://example.com/a/b", "c"), "https://example.com/a/c");
        assert_eq!(resolve("https://example.com/a/b", "../c"), "https://example.com/a/../c");
        assert_eq!(resolve("https://example.com", "x"), "https://example.com/x");
    }

    #[test]
    fn decodes_entities() {
        assert_eq!(decode("a &amp; b &lt;c&gt; &#39;d&#39;"), "a & b <c> 'd'");
    }
}
