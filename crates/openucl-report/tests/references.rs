//! The references printed by the program are to the OpenUCL Technical Guide, and exist there.

use std::path::Path;

fn sources(folder: &Path, found: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            let code: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.starts_with("//")).collect();
            found.push((path.display().to_string(), code.join("\n")));
        }
    }
}

/// The numbers after `word`: "5.22, 5.23", "4.2-4.4" and "9.1 with 8.3" are two each.
fn numbers(text: &str, word: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (at, _) in text.match_indices(word) {
        let mut rest = &text[at + word.len()..];
        loop {
            let end =
                rest.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == 'A')).unwrap_or(rest.len());
            let number = rest[..end].trim_end_matches('.');
            if !number.contains('.') {
                break;
            }
            found.push(number.to_string());
            let next = &rest[number.len()..];
            let Some(more) = [", ", "-", " with "].iter().find_map(|s| next.strip_prefix(s)) else { break };
            rest = more;
        }
    }
    found
}

#[test]
fn every_reference_is_in_the_guide() {
    let guide: Vec<&str> = include_str!("guide-numbers.txt").lines().collect();
    let mut files = Vec::new();
    for name in ["core", "data", "report", "cli", "gui"] {
        sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../openucl-{name}/src")), &mut files);
    }
    let mut cited = 0;
    for (file, code) in &files {
        for old in ["TG ", "(TG", "ProUCL Technical Guide", "the Technical Guide"] {
            assert!(!code.contains(old), "{file}: {old:?} is the guide of the EPA");
        }
        for (words, kind) in [
            (["eq. ", "Eq. "], "eq"),
            (["section ", "Section "], "section"),
            (["sections ", "Sections "], "section"),
        ] {
            for number in words.iter().flat_map(|word| numbers(code, word)) {
                assert!(guide.contains(&format!("{kind} {number}").as_str()), "{file}: no {kind} {number}");
                cited += 1;
            }
        }
    }
    assert!(cited > 80, "only {cited} references found");
}
