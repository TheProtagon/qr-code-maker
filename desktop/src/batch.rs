//! Helpers for the command-line tool (src/bin/qr-cli.rs): reading CSV for batch runs and turning a
//! CSV cell into a safe output file name. Kept in the library so they can be tested.

/// Parse CSV text (RFC 4180: commas, "quoted" cells with "" for a quote, CRLF or LF line ends,
/// line breaks inside quoted cells). Blank lines are skipped. A UTF-8 byte-order mark is ignored.
pub fn parse_csv(text: &str) -> Result<Vec<Vec<String>>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut chars = text.chars().peekable();
    let mut quoted = false; // inside a quoted cell
    let mut line = 1;
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    cell.push('"');
                }
                '"' => quoted = false,
                '\n' => {
                    line += 1;
                    cell.push('\n');
                }
                _ => cell.push(c),
            }
            continue;
        }
        match c {
            '"' if cell.is_empty() => quoted = true,
            '"' => return Err(format!("line {line}: a quote in the middle of a cell; wrap the whole cell in quotes and double the quote")),
            ',' => row.push(std::mem::take(&mut cell)),
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                row.push(std::mem::take(&mut cell));
                if !(row.len() == 1 && row[0].is_empty()) {
                    rows.push(std::mem::take(&mut row));
                } else {
                    row.clear();
                }
                line += 1;
            }
            _ => cell.push(c),
        }
    }
    if quoted {
        return Err("the file ends inside a quoted cell".into());
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    Ok(rows)
}

/// A file name from user text: letters, digits, space, '-', '_' and '.' kept, anything else becomes
/// '_', so a CSV can't write outside the output folder ("../x", "C:\x", "con"). Empty -> None.
pub fn safe_file_name(text: &str) -> Option<String> {
    let mut name: String = text
        .trim()
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.') { c } else { '_' })
        .collect();
    name = name.trim_matches(|c: char| c == '.' || c == ' ').to_string();
    if name.is_empty() {
        return None;
    }
    // Windows reserves these names whatever the extension.
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || ((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len() == 4 && stem.as_bytes()[3].is_ascii_digit());
    if reserved {
        name.insert(0, '_');
    }
    Some(name.chars().take(120).collect()) // by characters: truncate() would panic mid-character
}
