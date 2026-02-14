# Dossier 🗂️
***The Resilient Context Bundler.***

Dossier turns your source code—whether it's a whole directory, specific files, or a glob pattern—into a single, structured XML file. It is designed for **LLM Context Injection**, **Archival**, and **Code Reviews**.

Unlike other bundlers that just concatenate text, Dossier engineers for resilience. It ensures your code can be restored years from now, even on a machine that **doesn't have this tool installed**.

## Why Dossier?
* **Structured Context:** Uses XML so LLMs and parsers know exactly where files begin and end. No more hallucinated file boundaries.
* **Flexible Input:** Pack entire directories, specific files, or use glob patterns (e.g., `src/*.rs`) to capture exactly what you need.
* **Zero-Dependency Restore:** Every generated bundle contains **embedded, standalone restore instructions** in the header. You can unpack your code using standard tools found on almost every OS (PowerShell on Windows, Python 3 on Mac/Linux). Or with just a text editor; see the restore instructions.
* **Robust Encoding:** Uses a "Split CDATA" strategy to handle any character sequence (even `]]>`) without corruption, while keeping the XML human-readable.
* **Respects Git:** Automatically ignores files listed in `.gitignore` and `.dossier_ignore` when scanning directories.

## Installation
### From Source

```bash
git clone https://github.com/pbeffrey/dossier.git
cd dossier
cargo install --path .
```

## Usage

### 1. Packing (Create a Bundle)

Dossier accepts a list of files, directories, or glob patterns.

**Syntax:**

```bash
dossier pack <SOURCES>... [-o <output_file>] [--force]
```

**Examples:**

* **Standard:**
Pack the current directory recursively.<br/>
*See 'bundle.xml' for a file created this way from the dossier project directory.*
```bash
dossier pack .
```

* **Specific Files:**
Pack only the files you want to share.
```bash
dossier pack Cargo.toml src/main.rs README.md
```

* **Glob Patterns:**
Pack all Rust files in `src` and all Markdown files.
*(Note: Quote your patterns on Mac/Linux to prevent shell expansion)*
```bash
dossier pack "src/*.rs" "*.md"
```

* **The "Combo Meal":**
Mix directories, files, and globs.
```bash
dossier pack src "tests/*.rs" Cargo.toml -o context.xml
```

**Note:** When packing directories, Dossier respects `.gitignore`. To ignore additional files specific to Dossier, create a `.dossier_ignore` file.

### 2. Listing (Inspect a Bundle)

See what is inside a bundle without unpacking it.

```bash
dossier list [BUNDLE_FILE]
```

* **Example:** `dossier list context.xml`
* **Output:** Prints a table of file paths and their restored sizes.

### 3. Unpacking (Restore from Bundle)

If you have the dossier tool installed, you can unpack a bundle easily:

```bash
dossier unpack <BUNDLE_FILE> [-d <destination_dir>] [--force]
```

* **Example:** `dossier unpack context.xml -d ./restored_project`
* **Note:** Creates the destination directory if it doesn't exist. Warns you if the directory is not empty (unless `--force` is used).

### 4. Emergency Restore (The "Time Capsule")

**No Dossier? No Problem.**

Open `bundle.xml` in any text editor. The header contains copy-pasteable one-liners for:

* **Windows:** PowerShell (Standard on Win 10/11)
* **Linux/Mac:** Python 3 (Standard on most distros)

Simply copy the appropriate one-liner, paste it into your terminal, and your project is restored.

## Technical Details

**The "Inception" Problem**

XML CDATA blocks cannot contain the sequence `]]>`. If your source code contains this sequence (e.g., inside a Rust file parsing XML), standard bundling would create invalid XML.

Dossier detects this sequence and performs a "CDATA Split":

```text
...code]]>...  becomes  ...code]]]]><![CDATA[>...
```

This ensures the XML remains valid while preserving the exact byte-for-byte content of your source code upon restoration. It effectively stabilizes the architecture, allowing a dream (code) to exist within a dream (XML) without the projection collapsing.

## License

MIT
