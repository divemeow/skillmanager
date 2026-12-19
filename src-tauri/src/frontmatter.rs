use crate::models::{Frontmatter, Heading};

#[derive(Debug, Clone)]
pub struct ParsedSkill {
    pub frontmatter: Frontmatter,
    pub body: String,
    pub headings: Vec<Heading>,
}

fn split_frontmatter(text: &str) -> Option<(&str, &str)> {
    let mut lines = text.split_inclusive('\n');
    let first = lines.next()?;
    if first.trim() != "---" {
        return None;
    }
    let mut consumed = first.len();
    let fm_start = consumed;
    for line in lines {
        let trimmed = line.trim_end_matches(['\r', '\n']).trim_end();
        if trimmed == "---" || trimmed == "..." {
            let fm = &text[fm_start..consumed];
            let body = &text[consumed + line.len()..];
            return Some((fm, body));
        }
        consumed += line.len();
    }
    None
}

fn value_to_string(value: &serde_yaml::Value) -> String {
    match value {
        serde_yaml::Value::String(s) => s.trim().to_string(),
        serde_yaml::Value::Number(n) => n.to_string(),
        serde_yaml::Value::Bool(b) => b.to_string(),
        serde_yaml::Value::Sequence(items) => items
            .iter()
            .filter_map(|item| match item {
                serde_yaml::Value::String(s) => Some(s.trim().to_string()),
                serde_yaml::Value::Number(n) => Some(n.to_string()),
                serde_yaml::Value::Bool(b) => Some(b.to_string()),
                _ => None,
            })
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}

fn lookup(map: &serde_yaml::Mapping, keys: &[&str]) -> String {
    for key in keys {
        if let Some(value) = map.get(serde_yaml::Value::String((*key).to_string())) {
            let text = value_to_string(value);
            if !text.is_empty() {
                return text;
            }
        }
    }
    String::new()
}

fn parse_yaml_frontmatter(fm: &str) -> Frontmatter {
    let mapping = serde_yaml::from_str::<serde_yaml::Value>(fm)
        .ok()
        .and_then(|value| value.as_mapping().cloned());
    if let Some(map) = mapping {
        return Frontmatter {
            name: lookup(&map, &["name"]),
            description: lookup(&map, &["description", "summary"]),
            version: lookup(&map, &["version"]),
            license: lookup(&map, &["license"]),
            allowed_tools: lookup(&map, &["allowed-tools", "allowed_tools", "allowedTools"]),
        };
    }
    parse_fallback(fm)
}

/// Tolerant line parser used when YAML is malformed (common in hand-written skills).
fn parse_fallback(fm: &str) -> Frontmatter {
    let mut out = Frontmatter::default();
    let lines: Vec<&str> = fm.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let Some((raw_key, raw_val)) = line.split_once(':') else {
            i += 1;
            continue;
        };
        let key = raw_key.trim().to_ascii_lowercase();
        let mut val = raw_val.trim().to_string();
        if val.is_empty() || matches!(val.as_str(), "|" | ">" | "|-" | ">-" | "|+" | ">+") {
            let mut buf = Vec::new();
            let mut j = i + 1;
            while j < lines.len() {
                let next = lines[j];
                if !next.trim().is_empty() && !next.starts_with([' ', '\t']) {
                    break;
                }
                if !next.trim().is_empty() {
                    buf.push(next.trim());
                }
                j += 1;
            }
            if !buf.is_empty() {
                val = buf.join(" ");
            }
            i = j;
        } else {
            i += 1;
        }
        let target = match key.as_str() {
            "name" => &mut out.name,
            "description" | "summary" => &mut out.description,
            "version" => &mut out.version,
            "license" => &mut out.license,
            "allowed-tools" | "allowed_tools" | "allowedtools" => &mut out.allowed_tools,
            _ => continue,
        };
        if target.is_empty() {
            *target = val.trim_matches(['"', '\'']).trim().to_string();
        }
    }
    out
}

fn strip_md_inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '`' | '*' | '~' => {}
            '[' => {
                let mut label = String::new();
                for inner in chars.by_ref() {
                    if inner == ']' {
                        break;
                    }
                    label.push(inner);
                }
                if chars.peek() == Some(&'(') {
                    for inner in chars.by_ref() {
                        if inner == ')' {
                            break;
                        }
                    }
                }
                out.push_str(&label);
            }
            '<' => {
                let mut tag = String::new();
                for inner in chars.by_ref() {
                    if inner == '>' {
                        break;
                    }
                    tag.push(inner);
                }
                if tag.starts_with("http://") || tag.starts_with("https://") {
                    out.push_str(&tag);
                }
            }
            _ => out.push(ch),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn extract_headings(body: &str) -> Vec<Heading> {
    let mut headings = Vec::new();
    let mut in_fence = false;
    let mut fence_marker = String::new();
    for line in body.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let marker = trimmed.chars().take(3).collect::<String>();
            if !in_fence {
                in_fence = true;
                fence_marker = marker;
            } else if trimmed.starts_with(&fence_marker) {
                in_fence = false;
            }
            continue;
        }
        if in_fence {
            continue;
        }
        let hashes = line.bytes().take_while(|b| *b == b'#').count();
        if !(1..=6).contains(&hashes) {
            continue;
        }
        let rest = &line[hashes..];
        if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
            continue;
        }
        let text = rest.trim().trim_end_matches('#').trim();
        if text.is_empty() {
            continue;
        }
        let cleaned = strip_md_inline(text);
        if cleaned.is_empty() {
            continue;
        }
        headings.push(Heading {
            level: hashes as u8,
            text: cleaned,
        });
        if headings.len() >= 64 {
            break;
        }
    }
    headings
}

/// Truncate to at most `max_chars` Unicode scalar values, on a character boundary.
pub fn truncate_chars(input: &str, max_chars: usize) -> (String, bool) {
    match input.char_indices().nth(max_chars) {
        Some((byte_index, _)) => (input[..byte_index].to_string(), true),
        None => (input.to_string(), false),
    }
}

pub fn parse_skill(raw: &str) -> ParsedSkill {
    let text = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let (frontmatter, body_raw) = match split_frontmatter(text) {
        Some((fm, body)) => (parse_yaml_frontmatter(fm), body),
        None => (Frontmatter::default(), text),
    };
    let body = body_raw
        .strip_prefix("\r\n")
        .or_else(|| body_raw.strip_prefix('\n'))
        .unwrap_or(body_raw)
        .to_string();
    let headings = extract_headings(&body);
    ParsedSkill {
        frontmatter,
        body,
        headings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_yaml_frontmatter_and_body() {
        let raw = "\u{feff}---\nname: demo-skill\ndescription: >\n  line one\n  line two\nversion: 1.2.3\nlicense: MIT\nallowed-tools:\n  - Read\n  - Bash(git:*)\n---\n\n# Title\n\nBody text\n";
        let parsed = parse_skill(raw);
        assert_eq!(parsed.frontmatter.name, "demo-skill");
        assert_eq!(parsed.frontmatter.description, "line one line two");
        assert_eq!(parsed.frontmatter.version, "1.2.3");
        assert_eq!(parsed.frontmatter.license, "MIT");
        assert_eq!(parsed.frontmatter.allowed_tools, "Read, Bash(git:*)");
        assert!(parsed.body.starts_with("# Title"));
        assert_eq!(parsed.headings.len(), 1);
        assert_eq!(parsed.headings[0].text, "Title");
    }

    #[test]
    fn tolerates_malformed_yaml_with_fallback() {
        let raw = "---\nname: broken: yaml: here\ndescription: |\n  first\n  second\n---\nbody";
        let parsed = parse_skill(raw);
        assert_eq!(parsed.frontmatter.name, "broken: yaml: here");
        assert_eq!(parsed.frontmatter.description, "first second");
        assert_eq!(parsed.body, "body");
    }

    #[test]
    fn no_frontmatter_uses_whole_document() {
        let parsed = parse_skill("# Hello\nworld");
        assert!(parsed.frontmatter.name.is_empty());
        assert_eq!(parsed.body, "# Hello\nworld");
        assert_eq!(parsed.headings[0].text, "Hello");
    }

    #[test]
    fn headings_ignore_fenced_code_and_keep_levels() {
        let body = "# One\n```sh\n# not a heading\n```\n## Two **bold** `code`\n### Three ###\n";
        let headings = extract_headings(body);
        let texts: Vec<_> = headings
            .iter()
            .map(|h| (h.level, h.text.as_str()))
            .collect();
        assert_eq!(texts, vec![(1, "One"), (2, "Two bold code"), (3, "Three")]);
    }

    #[test]
    fn truncation_is_char_safe() {
        let (out, truncated) = truncate_chars("你好世界", 2);
        assert_eq!(out, "你好");
        assert!(truncated);
        let (out, truncated) = truncate_chars("abc", 5);
        assert_eq!(out, "abc");
        assert!(!truncated);
    }
}
