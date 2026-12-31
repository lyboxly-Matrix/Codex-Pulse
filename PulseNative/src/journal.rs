//! Classify the projected metadata returned by the journal query. The query
//! never supplies output bodies or tool arguments, and this module holds no I/O.
const SECOND: i64 = 10_000_000;
const RETRY: i32 = 1;
const FALLBACK: i32 = 2;
const REQUEST: i32 = 3;
const CONNECTED: i32 = 4;
const DATA: i32 = 5;
const FAILED: i32 = 6;
const CONNECTING: i32 = 7;
const WEBSOCKET: i32 = 8;

// The flags tell the managed journal which timestamp, if any, to store for
// this session. Interleaved sessions cannot consume each other's timestamps.
const START: i32 = 1;
const CLEAR_START: i32 = 2;
const RECORD_REQUEST: i32 = 4;
const CLEAR_REQUEST: i32 = 8;
const VIA_SOCKET: i32 = 16;

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct Event {
    pub(crate) duration: f64,
    pub(crate) kind: i32,
    pub(crate) level: i32,
    pub(crate) layer: i32,
    pub(crate) flags: i32,
    pub(crate) status: i32,
    pub(crate) cause: i32,
}

fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}
fn end(s: &str) -> bool {
    !s.starts_with(word)
}
fn optional(s: &str, c: char) -> &str {
    s.strip_prefix(c).unwrap_or(s)
}
fn separator(c: char) -> bool {
    matches!(c, ' ' | '-' | '_')
}

// A duration such as "503 ms" or a retry count must not be read as HTTP 503.
fn http_status(s: &str) -> Option<i32> {
    let rest = if let Some(mut tail) = s
        .strip_prefix("http_status")
        .or_else(|| s.strip_prefix("status"))
    {
        if let Some(next) = tail.strip_prefix("code").or_else(|| {
            tail.strip_prefix(separator)
                .and_then(|t| t.strip_prefix("code"))
        }) {
            tail = next;
        }
        tail
    } else {
        let mut tail = s.strip_prefix("http")?;
        if let Some(version) = tail.strip_prefix("/1").or_else(|| tail.strip_prefix("/2")) {
            tail = version;
            if let Some(minor) = version
                .strip_prefix('.')
                .and_then(|v| v.strip_prefix(|c: char| c.is_ascii_digit()))
            {
                tail = minor;
            }
        }
        tail
    };
    let rest = optional(rest, '"');
    let value = rest.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '='));
    if value.len() == rest.len() {
        return None;
    }
    let value = value.strip_prefix(['"', '\'', '(']).unwrap_or(value);
    let digits = value.get(..3)?;
    if !digits.starts_with(['4', '5']) || !end(&value[3..]) {
        return None;
    }
    digits.parse().ok()
}

fn timeout(s: &str) -> bool {
    let base = [
        "request_",
        "connect_",
        "connection_",
        "read_",
        "write_",
        "handshake_",
        "stream_",
        "socket_",
    ]
    .into_iter()
    .find_map(|p| s.strip_prefix(p))
    .unwrap_or(s);
    let Some(rest) = base
        .strip_prefix("timeout")
        .or_else(|| base.strip_prefix("etimedout"))
        .or_else(|| {
            base.strip_prefix("timed")
                .and_then(|t| t.strip_prefix(separator).unwrap_or(t).strip_prefix("out"))
        })
    else {
        return false;
    };
    if !end(rest) {
        return false;
    }
    // "timeout=30000" and "timeout":false are configuration fields.
    if let Some(value) = optional(rest, '"').trim_start().strip_prefix([':', '=']) {
        let value = optional(value.trim_start(), '"');
        if value.starts_with("false") || value.starts_with(|c: char| c.is_ascii_digit()) {
            return false;
        }
    }
    true
}

fn interrupted(s: &str) -> bool {
    if [
        "broken pipe",
        "unexpected eof",
        "econnreset",
        "econnrefused",
        "dns error",
        "dns failure",
        "tls handshake failed",
    ]
    .into_iter()
    .any(|p| s.strip_prefix(p).is_some_and(end))
    {
        return true;
    }
    let Some(rest) = [
        "connection",
        "socket",
        "stream",
        "websocket",
        "transport",
        "tcp",
    ]
    .into_iter()
    .find_map(|p| s.strip_prefix(p)) else {
        return false;
    };
    if !rest.starts_with(separator) {
        return false;
    }
    let mut rest = rest.trim_start_matches(separator);
    if let Some(t) = rest
        .strip_prefix("was")
        .filter(|v| v.starts_with(separator))
    {
        rest = t.trim_start_matches(separator);
    }
    [
        "reset",
        "closed",
        "disconnected",
        "aborted",
        "refused",
        "interrupted",
        "broken",
    ]
    .into_iter()
    .any(|p| rest.strip_prefix(p).is_some_and(end))
}

pub(crate) fn classify(body: &str) -> (i32, i32) {
    let text = body.to_ascii_lowercase();
    let mut in_word = false;
    let mut cause = 0;
    for (i, c) in text.char_indices() {
        let at_start = !in_word && c.is_ascii_alphabetic();
        in_word = word(c);
        if !at_start {
            continue;
        }
        let rest = &text[i..];
        if let Some(code) = http_status(rest) {
            return (
                code,
                match code {
                    401 => 3,
                    403 => 4,
                    429 => 5,
                    500..=599 => 6,
                    _ => 7,
                },
            );
        }
        if cause != 2 && timeout(rest) {
            cause = 2;
        }
        if cause == 0 && interrupted(rest) {
            cause = 1;
        }
    }
    (0, cause)
}

pub(crate) fn parse(
    kind: i32,
    body: &str,
    handshake: i64,
    request: i64,
    via_socket: bool,
) -> Event {
    let mut e = Event {
        duration: -1.,
        kind,
        layer: 6,
        level: 1,
        ..Default::default()
    };
    let pending = (0..90 * SECOND).contains(&handshake);
    match kind {
        WEBSOCKET => {
            if body.contains("successfully connected") && body.contains("101") {
                e.kind = CONNECTED;
                e.status = 101;
                e.flags = CLEAR_START;
                if pending {
                    e.duration = handshake as f64 / 10_000.;
                }
            } else if body.contains("failed to connect") {
                e.kind = FAILED;
                e.level = 3;
                e.flags = CLEAR_START;
            } else if body.contains("connecting to Responses WebSocket") {
                e.kind = CONNECTING;
                e.level = 0;
                e.flags = START;
            } else {
                e.kind = 0;
                return e;
            }
        }
        RETRY | FALLBACK => {
            e.level = 2;
            e.flags = CLEAR_START | CLEAR_REQUEST;
            if kind == RETRY && !pending {
                e.layer = 7;
            }
        }
        REQUEST => {
            e.layer = 7;
            e.level = 0;
            e.flags = RECORD_REQUEST;
            if body == "ws" {
                e.flags |= VIA_SOCKET;
            }
        }
        DATA => {
            e.layer = 7;
            e.flags = CLEAR_REQUEST;
            if (0..600 * SECOND).contains(&request) {
                e.duration = request as f64 / 10_000.;
                if via_socket {
                    e.flags |= VIA_SOCKET;
                }
            }
        }
        0 => {} // classification only, for archived retries
        _ => {
            e.kind = 0;
            return e;
        }
    }
    if e.level >= 2 || e.kind == 0 {
        (e.status, e.cause) = classify(body);
        if e.status != 0 {
            e.level = 3;
        }
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn statuses_take_precedence() {
        for (body, status, cause) in [
            ("request_timeout status=429", 429, 5),
            ("HTTP/1.1 401 Unauthorized", 401, 3),
            ("\"status_code\": 403", 403, 4),
            ("response status 503", 503, 6),
            ("http_status=404", 404, 7),
            ("status code: 502", 502, 6),
            ("failed after 503 ms", 0, 0),
            ("HTTP 5039", 0, 0),
            ("nostatus=409", 0, 0),
            ("connection was reset", 0, 1),
            ("dns failure", 0, 1),
            ("tls handshake failed", 0, 1),
            ("已断开 stream disconnected before completion", 0, 1),
            ("timeout=30000", 0, 0),
            ("\"timeout\": false", 0, 0),
            ("socket_timed_out", 0, 2),
            ("etimedout", 0, 2),
            ("stream reset: timed out", 0, 2),
        ] {
            assert_eq!(classify(body), (status, cause), "{body}");
        }
    }
    #[test]
    fn timestamps_are_strict_and_retries_clear_pending_requests() {
        let msg = "successfully connected 101";
        assert_eq!(parse(WEBSOCKET, msg, 90 * SECOND, -1, false).duration, -1.);
        assert_eq!(parse(WEBSOCKET, msg, 12345, -1, false).duration, 1.2345);
        assert_eq!(parse(RETRY, "", -1, -1, false).layer, 7);
        assert_eq!(parse(RETRY, "", 0, -1, false).layer, 6);
        assert_eq!(
            parse(RETRY, "", 5, 1, true).flags,
            CLEAR_START | CLEAR_REQUEST
        );
        assert_eq!(parse(DATA, "", 0, 600 * SECOND, true).flags, CLEAR_REQUEST);
        assert_eq!(
            parse(DATA, "", 0, 599 * SECOND, true).flags,
            CLEAR_REQUEST | VIA_SOCKET
        );
    }
}
