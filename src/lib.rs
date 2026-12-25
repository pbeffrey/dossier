mod skeleton;

use anyhow::{Context, Result};
use ignore::WalkBuilder;
use quick_xml::events::{BytesCData, BytesEnd, BytesStart, Event};
use quick_xml::reader::Reader;
use quick_xml::writer::Writer;
use std::collections::HashSet; // For deduplication
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, BufWriter, Cursor, Read, Write};
use std::path::{Path, PathBuf};

const HEADER_INSTRUCTIONS: &str = include_str!("instructions.txt");

pub fn pack<W: Write>(targets: Vec<PathBuf>, writer: W, calling_only: bool) -> Result<()> {
    let mut final_writer = BufWriter::new(writer);

    // Write Header
    final_writer.write_all(HEADER_INSTRUCTIONS.as_bytes())?;

    let mut xml_writer = Writer::new(Cursor::new(Vec::new()));
    let mut root = BytesStart::new("dossier");
    if calling_only {
        root.push_attribute(("mode", "calling-only"));
    }
    xml_writer.write_event(Event::Start(root))?;

    // Hoist cwd outside the file loop
    let cwd = std::env::current_dir()?;

    // Track seen files to prevent duplicates
    let mut seen_paths: HashSet<PathBuf> = HashSet::new();

    for target in targets {
        if !target.exists() {
            // If user explicitly asked for a file that's missing, warn them
            println!("⚠️  Warning: '{}' not found. Skipping.", target.display());
            continue;
        }

        if target.is_file() {
            // CASE A: Explicit File
            process_file(
                &target,
                &cwd,
                calling_only,
                &mut xml_writer,
                &mut seen_paths,
            )?;
        } else if target.is_dir() {
            // CASE B: Directory -> Walk it recursively
            let walker = WalkBuilder::new(&target)
                .hidden(false)
                .git_ignore(true)
                .add_custom_ignore_filename(".dossier_ignore")
                .build();

            for result in walker {
                let entry = result?;
                let path = entry.path();
                if path.is_file() {
                    process_file(path, &cwd, calling_only, &mut xml_writer, &mut seen_paths)?;
                }
            }
        }
    }

    xml_writer.write_event(Event::End(BytesEnd::new("dossier")))?;
    let result = xml_writer.into_inner().into_inner();
    final_writer.write_all(&result)?;

    Ok(())
}

// Helper to write a single file entry safely
fn process_file<W: std::io::Write>(
    path: &Path,
    cwd: &Path,
    calling_only: bool,
    xml_writer: &mut Writer<W>,
    seen: &mut HashSet<PathBuf>,
) -> Result<()> {
    // 1. Canonicalize to ensure we spot duplicates (e.g. "./main.rs" vs "main.rs")
    let canonical = fs::canonicalize(path).unwrap_or(path.to_path_buf());

    if seen.contains(&canonical) {
        return Ok(()); // Already packed this file
    }
    seen.insert(canonical);

    // 2. Read
    if let Ok(content_str) = fs::read_to_string(path) {
        let payload = if calling_only {
            match skeleton::extract_skeleton(path, &content_str) {
                Some(skel) => skel,
                None => return Ok(()),
            }
        } else {
            content_str
        };

        // Make path relative to Current Working Directory for cleaner XML
        let rel_path = path.strip_prefix(cwd).unwrap_or(path);
        let path_str = rel_path.to_string_lossy().replace('\\', "/");

        // 3. Write
        let mut elem = BytesStart::new("file");
        elem.push_attribute(("path", path_str.as_ref()));
        xml_writer.write_event(Event::Start(elem))?;

        // The CDATA split trick
        let safe_content = payload.replace("]]]]><![CDATA[>", "]]]]]]><![CDATA[><![CDATA[>");
        xml_writer.write_event(Event::CData(BytesCData::new(&safe_content)))?;
        xml_writer.write_event(Event::End(BytesEnd::new("file")))?;
    }
    Ok(())
}

pub fn unpack<R: Read>(reader: R, input_path: &Path, output_dir: PathBuf) -> Result<()> {
    let mut xml_reader = Reader::from_reader(BufReader::new(reader));
    let mut buf = Vec::new();

    // This variable was missing. It tracks which file we are currently writing to.
    let mut current_path: Option<PathBuf> = None;

    // 1. Get the Absolute Path of the input file (so we can compare safely)
    // We use unwrap_or to be safe if the file is virtual/stdin.
    let input_abs = std::fs::canonicalize(input_path).unwrap_or(input_path.to_path_buf());

    // 2. Ensure output dir exists and get ITS absolute path
    fs::create_dir_all(&output_dir)?;
    let output_abs = std::fs::canonicalize(&output_dir)?;

    loop {
        match xml_reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) if e.name().as_ref() == b"dossier" => {
                if let Some(mode) = e.try_get_attribute("mode")? {
                    if mode.value.as_ref() == b"calling-only" {
                        anyhow::bail!(
                            "Refusing to unpack '{}' (mode=\"calling-only\"). Calling-only bundles cannot be unpacked.",
                            input_path.display()
                        );
                    }
                }
            }

            Ok(Event::Start(ref e)) if e.name().as_ref() == b"file" => {
                if let Some(attr) = e.try_get_attribute("path")? {
                    let raw_path = String::from_utf8_lossy(&attr.value).to_string();

                    // Mac/Linux Compatibility: Force forward slashes
                    let clean_path = raw_path.replace('\\', "/");

                    // 3. Construct the absolute target path
                    let target_abs = output_abs.join(&clean_path);

                    // --- COLLISION CHECK ---
                    // If the file we are about to write is the same one we are reading...
                    if target_abs == input_abs {
                        println!(
                            "⚠️  Skipping: '{}' (Cannot overwrite the active bundle file)",
                            clean_path
                        );
                        current_path = None; // Ensure we don't write data for this file
                        continue;
                    }
                    // -----------------------

                    if let Some(parent) = target_abs.parent() {
                        fs::create_dir_all(parent)?;
                    }

                    // Create/Truncate the file
                    File::create(&target_abs)?;

                    // Update the state so subsequent Text/CData events know where to write
                    current_path = Some(target_abs);
                }
            }

            // Append Content (CData)
            Ok(Event::CData(e)) => {
                if let Some(path) = &current_path {
                    let mut file = OpenOptions::new().append(true).open(path)?;
                    file.write_all(&e.into_inner())?;
                }
            }

            // Append Content (Standard Text)
            Ok(Event::Text(e)) => {
                if let Some(path) = &current_path {
                    let mut file = OpenOptions::new().append(true).open(path)?;
                    file.write_all(e.unescape()?.as_bytes())?;
                }
            }

            // End of File Tag
            Ok(Event::End(ref e)) if e.name().as_ref() == b"file" => {
                current_path = None;
            }

            Ok(Event::Eof) => break,
            Err(e) => return Err(e.into()),
            _ => (),
        }
        buf.clear();
    }
    Ok(())
}

pub fn list<R: Read>(reader: R) -> Result<()> {
    let mut xml_reader = Reader::from_reader(BufReader::new(reader));
    let mut buf = Vec::new();

    let mut current_path: Option<String> = None;
    let mut current_size: usize = 0;
    let mut total_files = 0;
    let mut total_bytes: usize = 0;

    println!("{:<60} | {:>10}", "FILE PATH", "SIZE");
    println!("{:-<60}-|-{:-<10}", "", "");

    loop {
        match xml_reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) if e.name().as_ref() == b"file" => {
                if let Some(attr) = e.try_get_attribute("path")? {
                    current_path = Some(String::from_utf8_lossy(&attr.value).to_string());
                    current_size = 0;
                }
            }
            Ok(Event::CData(data)) => {
                if current_path.is_some() {
                    current_size += data.len();
                }
            }
            Ok(Event::Text(data)) => {
                if current_path.is_some() {
                    current_size += data.unescape()?.len();
                }
            }
            Ok(Event::End(ref e)) if e.name().as_ref() == b"file" => {
                if let Some(path) = current_path.take() {
                    println!("{:<60} | {:>10}", path, format_size(current_size));
                    total_files += 1;
                    total_bytes += current_size;
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(e.into()),
            _ => (),
        }
        buf.clear();
    }

    println!("{:-<73}", "");
    println!("Total: {} files, {}", total_files, format_size(total_bytes));

    Ok(())
}

fn format_size(bytes: usize) -> String {
    const KB: usize = 1024;
    const MB: usize = 1024 * KB;

    if bytes >= MB {
        format!("{:.1} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.1} KB", bytes as f64 / KB as f64)
    } else {
        format!("{} B", bytes)
    }
}
