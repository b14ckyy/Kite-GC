// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// KML names and descriptions (often HTML, often double-escaped) -> plain text. No markup survives.

/// Names, one line.
pub const NAME_CAP: usize = 200;
/// Descriptions plus extended data.
pub const TEXT_CAP: usize = 4000;

/// One line: entities decoded, tags stripped, whitespace collapsed, capped to `cap` chars.
pub fn to_line(s: &str, cap: usize) -> String {
    let plain = to_plain(s, usize::MAX);
    let mut out = String::with_capacity(plain.len());
    for word in plain.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    cap_chars(out, cap)
}

/// Multi-line plain text; a two-cell table row becomes "key: value", empty lines are dropped.
pub fn to_plain(s: &str, cap: usize) -> String {
    let text = if looks_like_html(s) {
        html_to_text(s)
    } else {
        let decoded = decode_entities(s);
        let lines: Vec<&str> = decoded.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        lines.join("\n")
    };
    cap_chars(text, cap)
}

pub fn cap_chars(s: String, cap: usize) -> String {
    match s.char_indices().nth(cap) {
        None => s,
        Some(_) => {
            let keep = cap.saturating_sub(1);
            let mut out: String = s.chars().take(keep).collect();
            out.push('\u{2026}');
            out
        }
    }
}

fn looks_like_html(s: &str) -> bool {
    let b = s.as_bytes();
    b.windows(2).any(|w| w[0] == b'<' && (w[1].is_ascii_alphabetic() || w[1] == b'/' || w[1] == b'!'))
}

#[derive(Default)]
struct HtmlOut {
    lines: Vec<String>,
    line: String,
    in_row: bool,
    cells: Vec<String>,
    cell: Option<String>,
}

impl HtmlOut {
    fn text(&mut self, raw: &str) {
        let decoded = decode_entities(raw);
        if let Some(cell) = self.cell.as_mut() {
            push_collapsed(cell, &decoded);
        } else if !self.in_row {
            push_collapsed(&mut self.line, &decoded);
        }
    }

    fn newline(&mut self) {
        let l = self.line.trim();
        if !l.is_empty() {
            self.lines.push(l.to_string());
        }
        self.line.clear();
    }

    fn soft_break(&mut self) {
        match self.cell.as_mut() {
            Some(cell) => push_collapsed(cell, " "),
            None => self.newline(),
        }
    }

    fn close_cell(&mut self) {
        if let Some(c) = self.cell.take() {
            self.cells.push(c.trim().to_string());
        }
    }

    fn flush_row(&mut self) {
        self.close_cell();
        self.in_row = false;
        let cells: Vec<String> = std::mem::take(&mut self.cells);
        let row = match cells.as_slice() {
            [k, v] if !k.is_empty() && !v.is_empty() => {
                if k.ends_with(':') { format!("{k} {v}") } else { format!("{k}: {v}") }
            }
            _ => cells.iter().filter(|c| !c.is_empty()).cloned().collect::<Vec<_>>().join(" | "),
        };
        if !row.is_empty() {
            self.newline();
            self.lines.push(row);
        }
    }

    fn tag(&mut self, name: &str, closing: bool) {
        match name {
            "br" => self.soft_break(),
            "tr" => {
                self.flush_row();
                if !closing {
                    self.newline();
                    self.in_row = true;
                }
            }
            "td" | "th" => {
                self.close_cell();
                if !closing {
                    if !self.in_row {
                        self.newline();
                        self.in_row = true;
                    }
                    self.cell = Some(String::new());
                }
            }
            "table" => {
                self.flush_row();
                self.newline();
            }
            "p" | "div" | "li" | "ul" | "ol" | "dl" | "dt" | "dd" | "hr" | "h1" | "h2" | "h3" | "h4" | "h5"
            | "h6" | "blockquote" | "pre" | "center" | "caption" | "section" | "article" | "header"
            | "footer" | "title" | "address" => self.soft_break(),
            _ => {}
        }
    }

    fn finish(mut self) -> String {
        self.flush_row();
        self.newline();
        self.lines.join("\n")
    }
}

fn push_collapsed(buf: &mut String, text: &str) {
    for c in text.chars() {
        if c.is_whitespace() {
            if !buf.is_empty() && !buf.ends_with(' ') {
                buf.push(' ');
            }
        } else {
            buf.push(c);
        }
    }
}

fn find_ci(hay: &str, from: usize, needle: &str) -> Option<usize> {
    let h = hay.as_bytes().get(from..)?;
    let n = needle.as_bytes();
    h.windows(n.len()).position(|w| w.eq_ignore_ascii_case(n)).map(|p| p + from)
}

fn html_to_text(s: &str) -> String {
    let mut out = HtmlOut::default();
    let b = s.as_bytes();
    let mut i = 0;
    let mut text_start = 0;
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        let next = b.get(i + 1).copied().unwrap_or(0);
        if !(next.is_ascii_alphabetic() || next == b'/' || next == b'!' || next == b'?') {
            i += 1;
            continue;
        }
        out.text(&s[text_start..i]);
        // All delimiters searched below are ASCII, so every index lands on a char boundary.
        if s[i..].starts_with("<!--") {
            i = s[i + 4..].find("-->").map_or(b.len(), |p| i + 4 + p + 3);
            text_start = i;
            continue;
        }
        let Some(rel) = s[i..].find('>') else {
            text_start = i;
            break;
        };
        let inner = &s[i + 1..i + rel];
        i += rel + 1;
        text_start = i;
        let closing = inner.starts_with('/');
        let name: String = inner
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        if !closing && (name == "script" || name == "style") {
            let end = format!("</{name}");
            i = find_ci(s, i, &end).map_or(b.len(), |p| s[p..].find('>').map_or(b.len(), |q| p + q + 1));
            text_start = i;
            continue;
        }
        out.tag(&name, closing);
    }
    if text_start < b.len() {
        out.text(&s[text_start..]);
    }
    out.finish()
}

/// Decodes HTML character references (named, decimal, hex). Unknown ones stay as written.
pub fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let semi = after.bytes().take(33).position(|c| c == b';');
        let resolved = semi.and_then(|p| resolve_entity(&after[..p]).map(|c| (c, p)));
        match resolved {
            Some((c, p)) => {
                out.push(c);
                rest = &after[p + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn resolve_entity(name: &str) -> Option<char> {
    if let Some(num) = name.strip_prefix('#') {
        let code = match num.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => num.parse::<u32>().ok()?,
        };
        return char::from_u32(code).filter(|&c| c != '\0');
    }
    if let Some(i) = LATIN1.iter().position(|&n| n == name) {
        return char::from_u32(160 + i as u32);
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "euro" => '\u{20ac}',
        "ndash" => '\u{2013}',
        "mdash" => '\u{2014}',
        "minus" => '\u{2212}',
        "hellip" => '\u{2026}',
        "bull" => '\u{2022}',
        "lsquo" => '\u{2018}',
        "rsquo" => '\u{2019}',
        "sbquo" => '\u{201a}',
        "ldquo" => '\u{201c}',
        "rdquo" => '\u{201d}',
        "bdquo" => '\u{201e}',
        "lsaquo" => '\u{2039}',
        "rsaquo" => '\u{203a}',
        "trade" => '\u{2122}',
        "permil" => '\u{2030}',
        "dagger" => '\u{2020}',
        "Dagger" => '\u{2021}',
        "thinsp" | "ensp" | "emsp" => ' ',
        "OElig" => '\u{152}',
        "oelig" => '\u{153}',
        "Scaron" => '\u{160}',
        "scaron" => '\u{161}',
        "Yuml" => '\u{178}',
        "larr" => '\u{2190}',
        "uarr" => '\u{2191}',
        "rarr" => '\u{2192}',
        "darr" => '\u{2193}',
        "harr" => '\u{2194}',
        "le" => '\u{2264}',
        "ge" => '\u{2265}',
        "ne" => '\u{2260}',
        "asymp" => '\u{2248}',
        "infin" => '\u{221e}',
        _ => return None,
    })
}

/// HTML names of U+00A0..=U+00FF, in code point order.
const LATIN1: [&str; 96] = [
    "nbsp", "iexcl", "cent", "pound", "curren", "yen", "brvbar", "sect", "uml", "copy", "ordf", "laquo",
    "not", "shy", "reg", "macr", "deg", "plusmn", "sup2", "sup3", "acute", "micro", "para", "middot",
    "cedil", "sup1", "ordm", "raquo", "frac14", "frac12", "frac34", "iquest", "Agrave", "Aacute", "Acirc",
    "Atilde", "Auml", "Aring", "AElig", "Ccedil", "Egrave", "Eacute", "Ecirc", "Euml", "Igrave", "Iacute",
    "Icirc", "Iuml", "ETH", "Ntilde", "Ograve", "Oacute", "Ocirc", "Otilde", "Ouml", "times", "Oslash",
    "Ugrave", "Uacute", "Ucirc", "Uuml", "Yacute", "THORN", "szlig", "agrave", "aacute", "acirc", "atilde",
    "auml", "aring", "aelig", "ccedil", "egrave", "eacute", "ecirc", "euml", "igrave", "iacute", "icirc",
    "iuml", "eth", "ntilde", "ograve", "oacute", "ocirc", "otilde", "ouml", "divide", "oslash", "ugrave",
    "uacute", "ucirc", "uuml", "yacute", "thorn", "yuml",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entities_named_numeric_unknown() {
        assert_eq!(decode_entities("Luftr&auml;ume &#228;&#xE4; &bogus; a & b"), "Luftr\u{e4}ume \u{e4}\u{e4} &bogus; a & b");
        assert_eq!(decode_entities("&szlig;&nbsp;&deg;&yuml;"), "\u{df}\u{a0}\u{b0}\u{ff}");
        assert_eq!(decode_entities("&#0;&#xFFFFFFFF;&"), "&#0;&#xFFFFFFFF;&");
    }

    #[test]
    fn html_table_rows_become_key_value() {
        let html = "<html><body><table border=\"1\"><tr><th colspan=\"2\">CTR Frankfurt</th></tr>\
            <tr><td>Class</td><td>D</td></tr><tr><td><b>Lower</b></td><td>GND</td></tr>\
            <tr><td>Upper:</td><td>2500 ft</td></tr></table>\
            <p>See <a href=\"https://example.org/x\">the chart</a></p><script>alert(1)</script>\
            <!-- hidden --><br/>last &amp; final</body></html>";
        assert_eq!(
            to_plain(html, TEXT_CAP),
            "CTR Frankfurt\nClass: D\nLower: GND\nUpper: 2500 ft\nSee the chart\nlast & final"
        );
    }

    #[test]
    fn plain_text_keeps_lines_and_lone_angles() {
        assert_eq!(to_plain("  first\n\n  second < third  \n", TEXT_CAP), "first\nsecond < third");
        assert_eq!(to_line("A <b>bold</b>\n name", NAME_CAP), "A bold name");
    }

    #[test]
    fn caps_and_broken_markup_do_not_panic() {
        assert_eq!(to_line("\u{e4}\u{e4}\u{e4}\u{e4}", 3), "\u{e4}\u{e4}\u{2026}");
        for s in ["<", "<a", "<!--", "<td>x", "</tr>", "<script>", "<tr><td>a<td>b<td>c", "&#", "&;", "<<<>>>"] {
            let _ = to_plain(s, TEXT_CAP);
            let _ = to_line(s, 1);
        }
        assert_eq!(to_plain("<tr><td>a<td>b<td>c", TEXT_CAP), "a | b | c");
    }
}
