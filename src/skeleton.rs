use std::path::Path;

pub fn extract_skeleton(path: &Path, content: &str) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "rs" => Some(extract_rust(content)),
        "c" | "cc" | "cpp" | "cxx" | "h" | "hh" | "hpp" | "hxx" => Some(extract_cpp(content)),
        "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" => Some(extract_js(content)),
        _ => None,
    }
}

fn extract_rust(content: &str) -> String {
    let mut out = String::new();
    let mut depth: usize = 0;
    let mut pending_sig: Option<(usize, String)> = None;

    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();

        if depth == 0 {
            if line.starts_with("///") || line.starts_with("mod ") || line.starts_with("pub mod ") {
                out.push_str(&format!("{line_no}: {line}\n"));
                continue;
            }

            if is_rust_item_start(line) {
                if line.ends_with(';') {
                    out.push_str(&format!("{line_no}: {line}\n"));
                    pending_sig = None;
                } else if let Some(sig) = line.strip_suffix('{') {
                    let header = sig.trim_end();
                    out.push_str(&format!("{line_no}: {header} {{ /* ... */ }}\n"));
                    pending_sig = None;
                } else {
                    pending_sig = Some((line_no, line.to_string()));
                }
            } else if let Some((start_line, mut sig)) = pending_sig.take() {
                if let Some(before_brace) = line.split('{').next() {
                    if !before_brace.trim().is_empty() {
                        sig.push(' ');
                        sig.push_str(before_brace.trim());
                    }
                    let suffix = if line.contains('{') {
                        " { /* ... */ }"
                    } else {
                        ""
                    };
                    out.push_str(&format!("{start_line}: {sig}{suffix}\n"));
                } else {
                    pending_sig = Some((start_line, sig));
                }
            }
        }

        depth = update_brace_depth(depth, raw_line);
    }

    out
}

fn is_rust_item_start(line: &str) -> bool {
    let prefixes = [
        "pub fn ",
        "async fn ",
        "pub async fn ",
        "unsafe fn ",
        "pub unsafe fn ",
        "fn ",
        "pub struct ",
        "struct ",
        "pub enum ",
        "enum ",
        "pub trait ",
        "trait ",
        "pub type ",
        "type ",
        "impl ",
        "pub const ",
        "pub static ",
    ];
    prefixes.iter().any(|p| line.starts_with(p))
}

fn extract_cpp(content: &str) -> String {
    let mut out = String::new();
    let mut depth: usize = 0;

    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();

        if depth == 0 {
            if line.starts_with("#include")
                || line.starts_with("#define")
                || line.starts_with("namespace ")
                || line.starts_with("class ")
                || line.starts_with("struct ")
                || line.starts_with("enum ")
                || line.starts_with("typedef ")
                || line.starts_with("using ")
            {
                let clean = line.trim_end_matches('{').trim_end();
                out.push_str(&format!("{line_no}: {clean}\n"));
            } else if !line.is_empty()
                && !line.starts_with("//")
                && !line.starts_with("/*")
                && line.contains('(')
                && (line.ends_with(';') || line.ends_with('{') || line.ends_with("const"))
            {
                let clean = line.trim_end_matches('{').trim_end();
                out.push_str(&format!("{line_no}: {clean}\n"));
            }
        }

        depth = update_brace_depth(depth, raw_line);
    }

    out
}

fn extract_js(content: &str) -> String {
    let mut out = String::new();
    let mut depth: usize = 0;

    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();

        if depth == 0 && is_js_decl(line) {
            let clean = line.trim_end_matches('{').trim_end();
            out.push_str(&format!("{line_no}: {clean}\n"));
        } else if depth == 1 && is_js_method(line) {
            let clean = line.trim_end_matches('{').trim_end();
            out.push_str(&format!("  {line_no}: {clean}\n"));
        }

        depth = update_brace_depth(depth, raw_line);
    }

    out
}

fn is_js_decl(line: &str) -> bool {
    let prefixes = [
        "export ",
        "function ",
        "async function ",
        "class ",
        "const ",
        "let ",
        "var ",
        "interface ",
        "type ",
    ];
    prefixes.iter().any(|p| line.starts_with(p))
}

fn is_js_method(line: &str) -> bool {
    if line.starts_with("if ")
        || line.starts_with("for ")
        || line.starts_with("while ")
        || line.starts_with("switch ")
        || line.starts_with("catch ")
        || line.starts_with("return ")
    {
        return false;
    }
    line.ends_with('{') && line.contains('(')
}

fn update_brace_depth(mut depth: usize, line: &str) -> usize {
    let mut in_string: Option<char> = None;
    let mut escaped = false;
    let mut chars = line.chars().peekable();

    while let Some(c) = chars.next() {
        if let Some(q) = in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == q {
                in_string = None;
            }
            continue;
        }

        if c == '/' && chars.peek() == Some(&'/') {
            break;
        }
        if c == '"' || c == '\'' || c == '`' {
            in_string = Some(c);
            continue;
        }
        if c == '{' {
            depth += 1;
        } else if c == '}' {
            depth = depth.saturating_sub(1);
        }
    }

    depth
}
