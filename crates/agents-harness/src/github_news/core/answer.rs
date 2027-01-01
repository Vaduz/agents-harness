//! What `gh api --include` prints: the status line, the headers, an empty line and the body.

/// One answer.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    pub etag: Option<String>,
    /// `X-Poll-Interval`: the seconds GitHub asks to be left alone for.
    pub poll_seconds: Option<u64>,
    pub body: String,
}

/// None when the text does not start with a status line: `gh` did not get an answer.
pub fn parse(text: &str) -> Option<Answer> {
    let mut lines = text.split_inclusive('\n');
    let first = lines.next()?;
    let mut answer = Answer {
        status: first.strip_prefix("HTTP/")?.split_whitespace().nth(1)?.parse().ok()?,
        ..Answer::default()
    };
    let mut read = first.len();
    for line in lines {
        read += line.len();
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        match name.to_ascii_lowercase().as_str() {
            "etag" => answer.etag = Some(value.trim().to_string()),
            "x-poll-interval" => answer.poll_seconds = value.trim().parse().ok(),
            _ => {}
        }
    }
    answer.body = text[read..].to_string();
    Some(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_the_headers_and_the_body_are_told_apart() {
        let found = parse("HTTP/2.0 200 OK\r\nEtag: W/\"abc\"\r\nX-Poll-Interval: 90\r\n\r\n[1]\n").unwrap();
        assert_eq!(
            found,
            Answer {
                status: 200,
                etag: Some("W/\"abc\"".into()),
                poll_seconds: Some(90),
                body: "[1]\n".into()
            }
        );
        // As measured on gh 2.108.0: a 304 has headers only.
        assert_eq!(parse("HTTP/2.0 304 Not Modified\r\n\r\n").unwrap().status, 304);
        assert_eq!(parse("error connecting to api.github.com"), None);
        assert_eq!(parse(""), None);
    }
}
