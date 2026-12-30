//! `labzero mcp`: AI assistants ask LabZero for tested reasons instead of making them up.
//! The Model Context Protocol, one JSON message per line on stdin and stdout
//! (<https://modelcontextprotocol.io/specification/2026-07-28>). Both kinds of clients are
//! served: those that open with `initialize`, and since 2026 those that do not.

use std::fmt::Write as _;
use std::io::{BufRead, Write};
use std::sync::Arc;

use crate::board::Board;
use crate::review::{read_moves, turning_points};
use crate::uci::parse_position;
use crate::why::{explain, read_move, DEFAULT_NODES};

/// The newest first.
const VERSIONS: [&str; 4] = ["2026-07-28", "2025-11-25", "2025-06-18", "2024-11-05"];

const INSTRUCTIONS: &str = "LabZero is a chess engine that explains moves. It tests every \
reason by experiment and says how likely it is to be true. When you explain chess to a person, \
give these reasons with their certainty and add none of your own: an untested reason is often \
wrong. Points are the expected score out of 100 for the side named: 50 is an equal game.";

/// Repeated with every answer: assistants like to add a reason and call it the engine's.
const ENDING: &str = "\n\n(These are all the reasons that passed the tests. If you say anything \
else about why a move is good or bad, call it your own untested guess.)";

const TOOLS: &str = r#"[{"name":"explain_move","title":"Explain a chess move","description":"Says why a chess move is good or bad, with reasons tested by experiment and how sure each one is. Without a move, it finds the best one and explains it.","inputSchema":{"type":"object","properties":{"position":{"type":"string","description":"A FEN, or startpos (the default)."},"moves":{"type":"string","description":"Moves already played from that position, such as: e4 e5 Nf3"},"move":{"type":"string","description":"The move to explain, such as Nf3 or g1f3. Leave it out for the best move."}}},"annotations":{"readOnlyHint":true,"openWorldHint":false}},{"name":"review_game","title":"Review a chess game","description":"Finds the turning points of a chess game, up to six, and says for each what was better and why, with tested reasons. A long game can take a minute.","inputSchema":{"type":"object","properties":{"moves":{"type":"string","description":"All moves of the game without comments, such as: 1. e4 e5 2. Nf3"},"position":{"type":"string","description":"The starting position as a FEN, if it is not the usual one."}},"required":["moves"]},"annotations":{"readOnlyHint":true,"openWorldHint":false}}]"#;

pub fn run(input: impl BufRead, mut output: impl Write) -> std::io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(answer) = answer(&line) {
            writeln!(output, "{answer}")?;
            output.flush()?;
        }
    }
    Ok(())
}

/// The answer to one message; none to a notification.
fn answer(line: &str) -> Option<String> {
    let fail = |id: &str, code: i32, message: &str, more: &str| {
        let message = quote(message);
        format!(
            r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":{code},"message":{message}{more}}}}}"#
        )
    };
    let Some(message) = Json::read(line) else {
        return Some(fail("null", -32700, "Parse error", ""));
    };
    let Some(method) = message.text("method") else {
        // An answer to a request; we never send any.
        let ours = message.get("result").or(message.get("error")).is_some();
        return (!ours).then(|| fail("null", -32600, "Invalid request", ""));
    };
    let id = match message.get("id")? {
        Json::Number(n) => n.clone(),
        Json::Text(t) => quote(t),
        _ => return Some(fail("null", -32600, "Invalid request", "")),
    };
    let none = Json::Null;
    let params = message.get("params").unwrap_or(&none);
    let asked = params
        .get("_meta")
        .and_then(|m| m.text("io.modelcontextprotocol/protocolVersion"));
    if let Some(version) = asked.filter(|v| !VERSIONS.contains(v)) {
        let more = format!(
            r#","data":{{"supported":{},"requested":{}}}"#,
            list(&VERSIONS),
            quote(version)
        );
        return Some(fail(&id, -32022, "Unsupported protocol version", &more));
    }
    let server = format!(
        r#"{{"name":"labzero","title":"LabZero","version":"{}"}}"#,
        env!("CARGO_PKG_VERSION")
    );
    let about = format!(
        r#""capabilities":{{"tools":{{}}}},"instructions":{}"#,
        quote(INSTRUCTIONS)
    );
    let cache = r#""ttlMs":3600000,"cacheScope":"public""#;
    let result = match method {
        "initialize" => {
            let version = params
                .text("protocolVersion")
                .filter(|v| VERSIONS[1..].contains(v))
                .unwrap_or(VERSIONS[1]);
            format!(r#""protocolVersion":"{version}",{about},"serverInfo":{server}"#)
        }
        "server/discover" => format!(
            r#""supportedVersions":{},{about},"_meta":{{"io.modelcontextprotocol/serverInfo":{server}}},{cache}"#,
            list(&VERSIONS)
        ),
        "ping" => String::new(),
        "tools/list" => format!(r#""tools":{TOOLS},{cache}"#),
        "tools/call" => {
            let input = params.get("arguments").unwrap_or(&none);
            let done = match params.text("name") {
                Some("explain_move") => explain_move(input),
                Some("review_game") => review_game(input),
                _ => return Some(fail(&id, -32602, "Unknown tool", "")),
            };
            let bad = done.is_err();
            let text = quote(&done.unwrap_or_else(|error| error));
            format!(r#""content":[{{"type":"text","text":{text}}}],"isError":{bad}"#)
        }
        _ => return Some(fail(&id, -32601, "Method not found", "")),
    };
    let comma = if result.is_empty() { "" } else { "," };
    Some(format!(
        r#"{{"jsonrpc":"2.0","id":{id},"result":{{"resultType":"complete"{comma}{result}}}}}"#
    ))
}

fn position(input: &Json) -> Result<Board, String> {
    let text = input.text("position").unwrap_or("startpos").trim();
    parse_position(text)
        .ok()
        .filter(Board::is_playable)
        .ok_or_else(|| format!("{} is not a legal position (FEN).", quote(text)))
}

fn explain_move(input: &Json) -> Result<String, String> {
    let mut board = position(input)?;
    for mv in read_moves(&board, input.text("moves").unwrap_or(""))? {
        board.make_move(mv);
    }
    let mv = match input.text("move").unwrap_or("").trim() {
        "" => None,
        m => {
            Some(read_move(&board, m).ok_or_else(|| format!("{} is not a legal move.", quote(m)))?)
        }
    };
    explain(&board, mv, DEFAULT_NODES, &[], &Arc::default())
        .map(|a| a.text().join("\n") + ENDING)
        .ok_or_else(|| "The game is over in this position.".into())
}

fn review_game(input: &Json) -> Result<String, String> {
    let start = position(input)?;
    let moves = read_moves(&start, input.text("moves").unwrap_or(""))?;
    if moves.is_empty() {
        return Err("There are no moves to review.".into());
    }
    let turns = turning_points(&start, &moves, DEFAULT_NODES, &Arc::default());
    if turns.is_empty() {
        return Ok("No clear mistake. LabZero says nothing when it is not sure enough.".into());
    }
    let parts: Vec<String> = turns.iter().map(|t| t.text().join("\n")).collect();
    Ok(parts.join("\n\n") + ENDING)
}

/// Just enough JSON for the messages above.
enum Json {
    Null,
    Bool,
    Number(String),
    Text(String),
    List,
    Object(Vec<(String, Json)>),
}

impl Json {
    /// `None` if it is not JSON, or nested deeper than any sensible message.
    fn read(text: &str) -> Option<Json> {
        let mut rest = text.trim();
        let value = Self::value(&mut rest, 32)?;
        rest.trim().is_empty().then_some(value)
    }

    fn get(&self, name: &str) -> Option<&Json> {
        match self {
            Json::Object(o) => o.iter().find(|(k, _)| k == name).map(|(_, v)| v),
            _ => None,
        }
    }

    fn text(&self, name: &str) -> Option<&str> {
        match self.get(name)? {
            Json::Text(t) => Some(t),
            _ => None,
        }
    }

    fn value(rest: &mut &str, depth: u32) -> Option<Json> {
        *rest = rest.trim_start();
        match rest.chars().next()? {
            '{' => {
                let mut items = Vec::new();
                Self::items(rest, '}', depth, |rest, depth| {
                    let key = Self::string(rest)?;
                    *rest = rest.trim_start().strip_prefix(':')?;
                    items.push((key, Self::value(rest, depth)?));
                    Some(())
                })?;
                Some(Json::Object(items))
            }
            '[' => {
                Self::items(rest, ']', depth, |rest, depth| {
                    Self::value(rest, depth).map(|_| ())
                })?;
                Some(Json::List)
            }
            '"' => Self::string(rest).map(Json::Text),
            _ => {
                let end = rest
                    .find(|c: char| !c.is_ascii_alphanumeric() && !"+-.".contains(c))
                    .unwrap_or(rest.len());
                let (word, after) = rest.split_at(end);
                *rest = after;
                match word {
                    "null" => Some(Json::Null),
                    "true" | "false" => Some(Json::Bool),
                    _ => number(word).then(|| Json::Number(word.to_string())),
                }
            }
        }
    }

    /// The items of a list or object, with their brackets and commas.
    fn items(
        rest: &mut &str,
        close: char,
        depth: u32,
        mut item: impl FnMut(&mut &str, u32) -> Option<()>,
    ) -> Option<()> {
        let depth = depth.checked_sub(1)?;
        *rest = rest[1..].trim_start();
        if let Some(after) = rest.strip_prefix(close) {
            *rest = after;
            return Some(());
        }
        loop {
            *rest = rest.trim_start();
            item(rest, depth)?;
            *rest = rest.trim_start();
            if let Some(after) = rest.strip_prefix(close) {
                *rest = after;
                return Some(());
            }
            *rest = rest.strip_prefix(',')?;
        }
    }

    fn string(rest: &mut &str) -> Option<String> {
        let mut chars = rest.strip_prefix('"')?.chars();
        let mut units: Vec<u16> = Vec::new();
        loop {
            match chars.next()? {
                '"' => break,
                '\\' => units.push(match chars.next()? {
                    'n' => 10,
                    't' => 9,
                    'r' => 13,
                    'b' => 8,
                    'f' => 12,
                    'u' => {
                        let code = chars.as_str().get(..4)?;
                        chars = chars.as_str()[4..].chars();
                        u16::from_str_radix(code, 16).ok()?
                    }
                    c @ ('"' | '\\' | '/') => c as u16,
                    _ => return None,
                }),
                c => units.extend(c.encode_utf16(&mut [0; 2]).iter()),
            }
        }
        *rest = chars.as_str();
        Some(String::from_utf16_lossy(&units))
    }
}

/// Whether JSON allows this number. Rust reads more: `+1`, `01`, `1.`, `.5`, `inf`.
fn number(word: &str) -> bool {
    let digits = word.strip_prefix('-').unwrap_or(word);
    let whole = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    let after = digits[whole..].strip_prefix('.');
    whole > 0
        && (whole == 1 || !digits.starts_with('0'))
        && after.is_none_or(|a| a.starts_with(|c: char| c.is_ascii_digit()))
        && word.parse::<f64>().is_ok_and(f64::is_finite)
}

fn quote(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if c < ' ' => write!(out, "\\u{:04x}", c as u32).expect("a string"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn list(words: &[&str]) -> String {
    let words: Vec<String> = words.iter().map(|w| quote(w)).collect();
    format!("[{}]", words.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answer, which must itself be JSON.
    fn ask(message: &str) -> String {
        let a = answer(message).expect("an answer");
        assert!(Json::read(&a).is_some() && !a.contains('\n'), "{a}");
        a
    }

    fn call(tool: &str, input: &str) -> String {
        ask(&format!(
            r#"{{"jsonrpc":"2.0","id":"a","method":"tools/call","params":{{"name":"{tool}","arguments":{input}}}}}"#
        ))
    }

    #[test]
    fn greets_old_and_new_clients() {
        let old = ask(
            r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"x","version":"1"}}}"#,
        );
        assert!(
            old.starts_with(r#"{"jsonrpc":"2.0","id":0,"result":"#),
            "{old}"
        );
        assert!(old.contains(r#""protocolVersion":"2025-06-18""#), "{old}");
        assert!(answer(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
        let unknown = ask(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"1999-01-01"}}"#,
        );
        assert!(
            unknown.contains(r#""protocolVersion":"2025-11-25""#),
            "{unknown}"
        );
        let new = |version: &str| {
            ask(&format!(
                r#"{{"jsonrpc":"2.0","id":"d-1","method":"server/discover","params":{{"_meta":{{"io.modelcontextprotocol/protocolVersion":"{version}"}}}}}}"#
            ))
        };
        let good = new("2026-07-28");
        assert!(
            good.contains(r#""id":"d-1""#) && good.contains("supportedVersions"),
            "{good}"
        );
        assert!(new("1900-01-01").contains(r#""code":-32022"#));
        let tools = ask(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
        assert!(tools.contains("explain_move") && tools.contains("review_game"));
        assert!(ask(r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#).contains("result"));
    }

    #[test]
    fn explains_and_reviews() {
        let a = call(
            "explain_move",
            r#"{"position":"6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1"}"#,
        );
        assert!(
            a.contains("Rd8#: 100 points") && a.contains("It is checkmate."),
            "{a}"
        );
        assert!(a.contains(r#""isError":false"#), "{a}");
        let a = call(
            "review_game",
            r#"{"moves":"1. e4 e5 2. Bc4 Nc6 3. Qh5 Nf6 4. Qxf7# 1-0"}"#,
        );
        assert!(a.contains(r"3...Nf6 (Black)\n"), "{a}");
        for (tool, input) in [
            (
                "explain_move",
                r#"{"position":"8/8/8/8/8/8/8/8 w - - 0 1"}"#,
            ),
            ("explain_move", r#"{"position":"a \"b\" \u00e9"}"#),
            ("explain_move", r#"{"move":"e5"}"#),
            ("explain_move", r#"{"moves":"f3 e5 g4 Qh4#"}"#),
            ("review_game", r#"{"moves":"e4 e4"}"#),
            ("review_game", "{}"),
        ] {
            let a = call(tool, input);
            assert!(a.contains(r#""isError":true"#), "{input}: {a}");
        }
        assert!(call("play", "{}").contains("-32602"));
    }

    #[test]
    fn survives_bad_messages() {
        for bad in [
            "{",
            "nonsense",
            r#"{"a":1,}"#,
            r#""\ud"#,
            "[1 2]",
            "+1",
            "01",
            "-",
            "1.",
            ".5",
            "1.e4",
            "1e999",
            &"[".repeat(99_999),
        ] {
            assert!(ask(bad).contains("-32700"), "{bad}");
        }
        for odd in ["[]", "7", r#"{"id":1}"#, r#"{"id":null,"method":"ping"}"#] {
            assert!(ask(odd).contains("-32600"), "{odd}");
        }
        assert!(ask(r#"{"id":1,"method":"nothing"}"#).contains("-32601"));
        for good in ["0", "-1", "10.5", "1e4", "-0.5E-3"] {
            assert!(matches!(Json::read(good), Some(Json::Number(n)) if n == good));
        }
        let Some(Json::Text(t)) = Json::read(r#""\ud83d\ude00 \"é\"\n""#) else {
            panic!("a string");
        };
        assert_eq!(t, "😀 \"é\"\n");
        assert_eq!(quote(&t), r#""😀 \"é\"\n""#);
    }
}
