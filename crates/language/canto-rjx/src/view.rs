//! Normalize unquoted RJX binding attributes without touching quoted values or text.
use super::escape;
pub(super) fn attributes(view: &str) -> Result<String, String> {
    let mut result = String::with_capacity(view.len());
    let mut input = view;
    let mut tag = false;
    while let Some(ch) = input.chars().next() {
        input = &input[ch.len_utf8()..];
        match ch {
            '&' if !tag && result.ends_with(" in ") && !input.starts_with("amp;") => {
                result.push_str("&amp;");
                continue;
            }
            'b' if tag && input.starts_with("ind:") && result.ends_with(char::is_whitespace) => {
                result.push_str("bind-");
                input = &input[4..];
                continue;
            }
            '@' if tag && input.starts_with("click") => {
                result.push_str("rjx-click");
                input = &input[5..];
                continue;
            }
            '<' => tag = true,
            '>' => tag = false,
            '"' | '\'' if tag => {
                let (quoted, rest) = input.split_once(ch).ok_or("unclosed RJX attribute")?;
                result.push(ch);
                result.push_str(quoted);
                input = rest;
            }
            '=' if tag && input.trim_start().starts_with('{') => {
                let (value, rest) = input.trim_start()[1..]
                    .split_once('}')
                    .ok_or("unclosed RJX attribute binding")?;
                if value.contains('{') {
                    return Err("nested attribute expressions are not supported".into());
                }
                result.push_str("=\"");
                result.push_str(&escape(value.trim()));
                result.push('"');
                input = rest;
                continue;
            }
            _ => {}
        }
        result.push(ch);
    }
    Ok(result)
}
