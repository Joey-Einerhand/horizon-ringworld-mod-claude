//! The `key=value` text the ring's files are written in: one entry a line, `#` starts a comment,
//! and a backslash keeps the character after it (so `:` `=` `\` in keys are written `\:` `\=` `\\`).

use std::collections::BTreeMap;

/// `text` with `key` set to `value` on its own line (the last one, where it is written twice), or
/// added at the end; every other line stays as it was. Both are plain words, needing no escapes.
pub fn with(text: &str, key: &str, value: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let line = format!("{key}={value}");
    match lines.iter().rposition(|l| parse(l).contains_key(key)) {
        Some(at) => lines[at] = line,
        None => lines.push(line),
    }
    lines.join("\n") + "\n"
}

/// The entries of `text`; a later key wins.
pub fn parse(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        let mut key = String::new();
        let mut chars = line.chars();
        let mut found = false;
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    if let Some(n) = chars.next() {
                        key.push(n);
                    }
                }
                '=' | ':' => {
                    found = true;
                    break;
                }
                _ => key.push(c),
            }
        }
        let mut value = String::new();
        while found && let Some(c) = chars.next() {
            match c {
                '\\' => value.extend(chars.next()),
                _ => value.push(c),
            }
        }
        map.insert(key.trim().to_owned(), value.trim().to_owned());
    }
    map
}

/// `key` with the characters `parse` splits on escaped.
pub fn escape_key(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    for c in key.chars() {
        if matches!(c, ':' | '=' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_comments_and_escapes() {
        let text = "# a comment\nsize=default\n biome.minecraft\\:jungle = never\n\nempty\n";
        let m = parse(text);
        assert_eq!(m["size"], "default");
        assert_eq!(m["biome.minecraft:jungle"], "never");
        assert_eq!(m["empty"], "");
        assert_eq!(parse("spawnBiome=minecraft\\:plains")["spawnBiome"], "minecraft:plains");
        assert_eq!(m.len(), 3);
        let key = escape_key("structure.minecraft:igloo");
        assert_eq!(parse(&format!("{key}=always"))["structure.minecraft:igloo"], "always");
    }
}
