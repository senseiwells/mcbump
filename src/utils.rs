pub fn block_contents<'a>(src: &'a str, name: &str) -> Option<&'a str> {
    let start = src.find(name)? + name.len();
    let open = start + src[start..].find('{')?;

    if !src[start..open].trim().is_empty() {
        return None;
    }

    let mut depth = 0;
    for (i, c) in src[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&src[open + 1..open + i]);
                }
            }
            _ => {}
        }
    }
    None
}