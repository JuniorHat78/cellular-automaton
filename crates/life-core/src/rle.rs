use std::error::Error;
use std::fmt::{Display, Formatter};

use crate::model::{BoundingBox, Cell, Pattern};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RleError {
    MissingHeader,
    InvalidHeader(String),
    InvalidNumber(String),
    UnsupportedRule(String),
    UnexpectedCharacter(char),
    MissingTerminator,
    BodyBeforeHeader,
    CoordinateOverflow,
    InvalidPosition(String),
}

impl Display for RleError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingHeader => write!(f, "RLE input is missing the x/y header"),
            Self::InvalidHeader(line) => write!(f, "invalid RLE header: {line}"),
            Self::InvalidNumber(value) => write!(f, "invalid numeric run count: {value}"),
            Self::UnsupportedRule(rule) => write!(
                f,
                "unsupported RLE rule '{rule}'. This project currently expects Conway Life (B3/S23)."
            ),
            Self::UnexpectedCharacter(ch) => write!(f, "unexpected RLE body character '{ch}'"),
            Self::MissingTerminator => write!(f, "RLE body is missing the '!' terminator"),
            Self::BodyBeforeHeader => write!(f, "RLE body appeared before the x/y header"),
            Self::CoordinateOverflow => write!(f, "RLE coordinates do not fit into i64"),
            Self::InvalidPosition(line) => write!(f, "invalid RLE #P position: {line}"),
        }
    }
}

impl Error for RleError {}

pub fn parse_rle(input: &str, default_name: impl Into<String>) -> Result<Pattern, RleError> {
    let default_name = default_name.into();
    let mut name = None;
    let mut header_seen = false;
    let mut header = None;
    let mut body = String::new();
    let mut origin = Cell::new(0, 0);

    for raw_line in input.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        if let Some(comment) = line.strip_prefix("#N") {
            name = Some(comment.trim().to_string());
            continue;
        }

        if let Some(comment) = line.strip_prefix("#P") {
            origin = parse_position(comment.trim())?;
            continue;
        }

        if line.starts_with('#') {
            continue;
        }

        if line.contains('=') && !header_seen {
            header = Some(parse_header(line)?);
            header_seen = true;
            continue;
        }

        if !header_seen {
            return Err(RleError::BodyBeforeHeader);
        }

        body.push_str(line);
    }

    let (width, height) = header.ok_or(RleError::MissingHeader)?;
    let cells = parse_body(&body, width, height, origin)?;
    Ok(Pattern::new(name.unwrap_or(default_name), cells))
}

pub fn serialize_rle(pattern: &Pattern) -> String {
    let bounds = pattern.bounding_box();
    let width = bounds.map_or(0, |bbox| bbox.width());
    let height = bounds.map_or(0, |bbox| bbox.height());
    let body = serialize_body(pattern, bounds);

    let mut lines = Vec::new();
    lines.push(format!("#N {}", pattern.name()));
    if let Some(bounds) = bounds {
        lines.push(format!("#P {} {}", bounds.min_x, bounds.min_y));
    }
    lines.push(format!("x = {width}, y = {height}, rule = B3/S23"));
    lines.extend(wrap_body(&body, 70));
    lines.join("\n")
}

fn parse_header(line: &str) -> Result<(usize, usize), RleError> {
    let mut width = None;
    let mut height = None;

    for part in line.split(',') {
        let (key, value) = part
            .split_once('=')
            .ok_or_else(|| RleError::InvalidHeader(line.to_string()))?;
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();

        match key.as_str() {
            "x" => width = Some(parse_usize(value)?),
            "y" => height = Some(parse_usize(value)?),
            "rule" => validate_rule(value)?,
            _ => {}
        }
    }

    match (width, height) {
        (Some(width), Some(height)) => Ok((width, height)),
        _ => Err(RleError::InvalidHeader(line.to_string())),
    }
}

fn validate_rule(rule: &str) -> Result<(), RleError> {
    let normalized = rule.trim().to_ascii_uppercase().replace(' ', "");
    match normalized.as_str() {
        "B3/S23" | "23/3" => Ok(()),
        other => Err(RleError::UnsupportedRule(other.to_string())),
    }
}

fn parse_usize(value: &str) -> Result<usize, RleError> {
    value
        .trim()
        .parse::<usize>()
        .map_err(|_| RleError::InvalidNumber(value.to_string()))
}

fn parse_position(value: &str) -> Result<Cell, RleError> {
    let values = value.split_whitespace().collect::<Vec<_>>();
    if values.len() != 2 {
        return Err(RleError::InvalidPosition(value.to_string()));
    }
    let x = values[0]
        .parse::<i64>()
        .map_err(|_| RleError::InvalidPosition(value.to_string()))?;
    let y = values[1]
        .parse::<i64>()
        .map_err(|_| RleError::InvalidPosition(value.to_string()))?;
    Ok(Cell::new(x, y))
}

fn parse_body(
    body: &str,
    width: usize,
    height: usize,
    origin: Cell,
) -> Result<Vec<Cell>, RleError> {
    let mut cells = Vec::new();
    let mut x = 0usize;
    let mut y = 0usize;
    let mut count = String::new();
    let mut terminated = false;

    for ch in body.chars() {
        match ch {
            '0'..='9' => count.push(ch),
            'b' | 'B' => {
                x = x
                    .checked_add(run_count(&mut count)?)
                    .ok_or(RleError::CoordinateOverflow)?;
            }
            'o' | 'O' => {
                let run = run_count(&mut count)?;
                for _ in 0..run {
                    let cell_x = i64::try_from(x).map_err(|_| RleError::CoordinateOverflow)?;
                    let cell_y = i64::try_from(y).map_err(|_| RleError::CoordinateOverflow)?;
                    cells.push(
                        Cell::new(cell_x, cell_y)
                            .checked_translate(origin.x, origin.y)
                            .ok_or(RleError::CoordinateOverflow)?,
                    );
                    x = x.checked_add(1).ok_or(RleError::CoordinateOverflow)?;
                }
            }
            '$' => {
                y = y
                    .checked_add(run_count(&mut count)?)
                    .ok_or(RleError::CoordinateOverflow)?;
                x = 0;
            }
            '!' => {
                terminated = true;
                break;
            }
            c if c.is_whitespace() => {}
            other => return Err(RleError::UnexpectedCharacter(other)),
        }
    }

    if !terminated {
        return Err(RleError::MissingTerminator);
    }

    let body_bounds = BoundingBox::from_cells_iter(cells.iter().copied());
    if let Some(bounds) = body_bounds
        && (bounds.width() > width || bounds.height() > height)
    {
        return Err(RleError::InvalidHeader(format!(
            "encoded body exceeds declared size x = {width}, y = {height}"
        )));
    }

    Ok(cells)
}

fn run_count(buffer: &mut String) -> Result<usize, RleError> {
    if buffer.is_empty() {
        return Ok(1);
    }

    let value = parse_usize(buffer)?;
    buffer.clear();
    Ok(value)
}

fn serialize_body(pattern: &Pattern, bounds: Option<BoundingBox>) -> String {
    let Some(bounds) = bounds else {
        return "!".to_string();
    };

    let width = bounds.width();
    let height = bounds.height();
    let normalized = pattern
        .cells()
        .iter()
        .copied()
        .map(|cell| {
            Cell::new(
                cell.x.saturating_sub(bounds.min_x),
                cell.y.saturating_sub(bounds.min_y),
            )
        })
        .collect::<std::collections::BTreeSet<_>>();

    let mut rows = Vec::with_capacity(height);
    for y in 0..height {
        let mut last_live = None;
        for x in 0..width {
            if normalized.contains(&Cell::new(x as i64, y as i64)) {
                last_live = Some(x);
            }
        }

        let Some(last_live) = last_live else {
            rows.push(String::new());
            continue;
        };

        let mut row = String::new();
        let mut current_live = normalized.contains(&Cell::new(0, y as i64));
        let mut run = 0usize;

        for x in 0..=last_live {
            let live = normalized.contains(&Cell::new(x as i64, y as i64));
            if x == 0 {
                current_live = live;
                run = 1;
                continue;
            }

            if live == current_live {
                run += 1;
            } else {
                append_run(&mut row, run, if current_live { 'o' } else { 'b' });
                current_live = live;
                run = 1;
            }
        }

        append_run(&mut row, run, if current_live { 'o' } else { 'b' });
        rows.push(row);
    }

    let mut body = String::new();
    let mut pending_row_advance = 0usize;

    for row in rows {
        pending_row_advance += 1;
        if row.is_empty() {
            continue;
        }

        if !body.is_empty() {
            append_run(&mut body, pending_row_advance, '$');
        }

        body.push_str(&row);
        pending_row_advance = 0;
    }

    body.push('!');
    body
}

fn append_run(output: &mut String, run: usize, token: char) {
    if run > 1 {
        output.push_str(&run.to_string());
    }
    output.push(token);
}

fn wrap_body(body: &str, width: usize) -> Vec<String> {
    if body.len() <= width {
        return vec![body.to_string()];
    }

    let mut lines = Vec::new();
    let mut current = String::new();

    for ch in body.chars() {
        current.push(ch);
        if current.len() >= width {
            lines.push(std::mem::take(&mut current));
        }
    }

    if !current.is_empty() {
        lines.push(current);
    }

    lines
}

#[cfg(test)]
mod tests {
    use crate::patterns;

    use super::{RleError, parse_rle, serialize_rle};

    #[test]
    fn parse_rle_reads_a_glider() {
        let source = "\
#N glider\n\
x = 3, y = 3, rule = B3/S23\n\
bob$2bo$3o!\n";
        let pattern = parse_rle(source, "fallback").expect("RLE should parse");

        assert_eq!(pattern, patterns::glider());
        assert_eq!(pattern.name(), "glider");
    }

    #[test]
    fn serialize_rle_round_trips_a_pattern() {
        let original = patterns::lightweight_spaceship().translated(10, -3);
        let encoded = serialize_rle(&original);
        let decoded = parse_rle(&encoded, "fallback").expect("serialized RLE should parse");

        assert_eq!(decoded.cells(), original.cells());
        assert!(encoded.contains("#P 10 -3"));
    }

    #[test]
    fn parse_rle_rejects_non_life_rules() {
        let source = "x = 3, y = 3, rule = B36/S23\nbob$2bo$3o!";
        let error = parse_rle(source, "bad").expect_err("rule should be rejected");

        assert_eq!(error, RleError::UnsupportedRule("B36/S23".to_string()));
    }

    #[test]
    fn serialize_empty_pattern_is_valid_rle() {
        let pattern = crate::Pattern::new("empty", Vec::new());
        let encoded = serialize_rle(&pattern);
        assert!(encoded.contains("x = 0, y = 0"));
        assert!(encoded.ends_with('!'));
    }

    #[test]
    fn positioned_rle_checks_coordinate_overflow() {
        let source = "#P 9223372036854775807 0\nx = 2, y = 1\n2o!";
        assert_eq!(
            parse_rle(source, "overflow"),
            Err(RleError::CoordinateOverflow)
        );
    }

    #[test]
    fn invalid_position_is_rejected() {
        let source = "#P nope 4\nx = 1, y = 1\no!";
        assert!(matches!(
            parse_rle(source, "bad"),
            Err(RleError::InvalidPosition(_))
        ));
    }
}
