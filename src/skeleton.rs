use std::path::Path;

const MAX_SIG_LINES: usize = 6;

pub fn extract_skeleton(path: &Path, content: &str) -> Option<String> {
    if content.trim().is_empty() {
        return None;
    }

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.to_ascii_lowercase())?;

    if is_vendor_or_minified(&file_name) {
        return None;
    }

    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let out = match ext.as_str() {
        "rs" => extract_rust(content),
        "c" | "cc" | "cpp" | "cxx" | "h" | "hh" | "hpp" | "hxx" => extract_cpp(content),
        "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" => extract_js(content),
        _ => return None,
    };

    if out.trim().is_empty() {
        None
    } else {
        Some(out)
    }
}

fn is_vendor_or_minified(file_name: &str) -> bool {
    file_name == "clipper.js"
        || file_name.ends_with(".min.js")
        || file_name.ends_with(".bundle.js")
        || file_name.contains(".min.")
}

fn extract_rust(content: &str) -> String {
    let mut out = String::new();
    let mut depth: usize = 0;
    let mut pending: Option<PendingSig> = None;

    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();

        if let Some(mut sig) = pending.take() {
            append_sig_line(&mut sig, line);
            if sig.is_complete(line) || sig.lines_seen >= MAX_SIG_LINES {
                out.push_str(&sig.format_rust());
            } else {
                pending = Some(sig);
            }
            depth = update_brace_depth(depth, raw_line);
            continue;
        }

        if depth == 0 {
            if line.starts_with("///") || line.starts_with("mod ") || line.starts_with("pub mod ") {
                out.push_str(&format!("{line_no}: {line}\n"));
            } else if is_rust_item_start(line) {
                let mut sig = PendingSig::new(line_no, line);
                if sig.is_complete(line) {
                    out.push_str(&sig.format_rust());
                } else {
                    pending = Some(sig);
                }
            }
        }

        depth = update_brace_depth(depth, raw_line);
    }

    if let Some(sig) = pending {
        out.push_str(&sig.format_rust());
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
    let mut pending: Option<PendingSig> = None;

    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();

        if let Some(mut sig) = pending.take() {
            append_sig_line(&mut sig, line);
            if sig.is_complete(line) || sig.lines_seen >= MAX_SIG_LINES {
                out.push_str(&sig.format_plain());
            } else {
                pending = Some(sig);
            }
            depth = update_brace_depth(depth, raw_line);
            continue;
        }

        if depth == 0 {
            if is_cpp_header_line(line) {
                let mut sig = PendingSig::new(line_no, line);
                if sig.is_complete(line) {
                    out.push_str(&sig.format_plain());
                } else {
                    pending = Some(sig);
                }
            } else if !line.is_empty()
                && !line.starts_with("//")
                && !line.starts_with("/*")
                && line.contains('(')
            {
                let mut sig = PendingSig::new(line_no, line);
                if sig.is_complete(line) {
                    out.push_str(&sig.format_plain());
                } else {
                    pending = Some(sig);
                }
            }
        }

        depth = update_brace_depth(depth, raw_line);
    }

    if let Some(sig) = pending {
        out.push_str(&sig.format_plain());
    }

    out
}

fn is_cpp_header_line(line: &str) -> bool {
    let prefixes = [
        "#include",
        "#define",
        "namespace ",
        "class ",
        "struct ",
        "enum ",
        "typedef ",
        "using ",
    ];
    prefixes.iter().any(|p| line.starts_with(p))
}

fn extract_js(content: &str) -> String {
    let mut out = String::new();
    let mut depth: usize = 0;

    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();

        if is_js_listener_noise(line) {
            depth = update_brace_depth(depth, raw_line);
            continue;
        }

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

fn is_js_listener_noise(line: &str) -> bool {
    line.contains(".addEventListener(")
        || line.ends_with(".onopen = () =>")
        || line.ends_with(".onclose = () =>")
        || line.ends_with(".onmessage = (event) =>")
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

struct PendingSig {
    start_line: usize,
    text: String,
    lines_seen: usize,
}

impl PendingSig {
    fn new(start_line: usize, first_line: &str) -> Self {
        Self {
            start_line,
            text: first_line.trim_end_matches('{').trim_end().to_string(),
            lines_seen: 1,
        }
    }

    fn is_complete(&self, line: &str) -> bool {
        line.contains('{') || line.ends_with(';')
    }

    fn format_rust(&self) -> String {
        if self.text.ends_with(';') {
            format!("{}: {}\n", self.start_line, self.text)
        } else {
            format!("{}: {} {{ /* ... */ }}\n", self.start_line, self.text)
        }
    }

    fn format_plain(&self) -> String {
        format!("{}: {}\n", self.start_line, self.text)
    }
}

fn append_sig_line(sig: &mut PendingSig, line: &str) {
    sig.lines_seen += 1;
    let trimmed = line.split('{').next().unwrap_or(line).trim();
    if !trimmed.is_empty() {
        sig.text.push(' ');
        sig.text.push_str(trimmed);
    }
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
