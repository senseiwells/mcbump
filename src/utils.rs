#[derive(Debug)]
pub struct Block<'a> {
    pub parents: Vec<&'a str>,
    pub contents: &'a str,
}

impl Block<'_> {
    pub fn is_inside(&self, name: &str) -> bool {
        self.parents.contains(&name)
    }
}

pub fn strip_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    while i < src.len() {
        let rest = &src[i..];
        if rest.starts_with("//") {
            i = rest.find('\n').map_or(src.len(), |n| i + n);
            out.push(' ');
        } else if rest.starts_with("/*") {
            i = rest[2..].find("*/").map_or(src.len(), |n| i + 2 + n + 2);
            out.push(' ');
        } else if rest.starts_with(['"', '\'']) {
            let end = skip_string(src, i);
            out.push_str(&src[i..end]);
            i = end;
        } else {
            let c = rest.chars().next().unwrap();
            out.push(c);
            i += c.len_utf8();
        }
    }
    out
}

pub fn find_blocks<'a>(src: &'a str, name: &str) -> Vec<Block<'a>> {
    let bytes = src.as_bytes();
    let mut blocks = Vec::new();
    let mut stack: Vec<(&str, usize)> = Vec::new();
    let mut last_ident = "";
    let mut paren_depth = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' | b'\'' => {
                i = skip_string(src, i);
                continue;
            }
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'{' => {
                stack.push((last_ident, i + 1));
                last_ident = "";
            }
            b'}' => {
                if let Some((block, start)) = stack.pop() {
                    if block == name {
                        let parents = stack.iter().map(|(parent, _)| *parent).collect();
                        blocks.push(Block { parents, contents: &src[start..i] });
                    }
                }
                last_ident = "";
            }
            b if b.is_ascii_alphabetic() || b == b'_' => {
                let end = src[i..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map_or(src.len(), |n| i + n);
                if paren_depth == 0 {
                    last_ident = &src[i..end];
                }
                i = end;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    blocks
}

fn skip_string(src: &str, start: usize) -> usize {
    let rest = &src[start..];
    if rest.starts_with("\"\"\"") {
        return rest[3..].find("\"\"\"").map_or(src.len(), |n| start + 3 + n + 3);
    }
    let bytes = src.as_bytes();
    let quote = bytes[start];
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'\n' => return i + 1,
            b if b == quote => return i + 1,
            _ => i += 1,
        }
    }
    src.len()
}