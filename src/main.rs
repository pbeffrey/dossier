use anyhow::Result;
use clap::{Parser, Subcommand};
use dossier::{list, pack, unpack};
use glob::glob;
use std::io::{self, Write};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "dossier")]
#[command(about = "The Resilient Context Bundler", long_about = None)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Pack files, directories, or glob patterns into a single XML bundle
    Pack {
        /// The source paths or glob patterns (e.g. "src" "*.md" "Cargo.toml")
        #[arg(required = true)]
        sources: Vec<String>,

        /// The output XML file
        #[arg(short, long, default_value = "bundle.xml")]
        output: PathBuf,

        /// Overwrite the output file if it exists without asking
        #[arg(short, long)]
        force: bool,

        /// Extract skeletons/signatures only (Rust, C++, JS); unpack is disabled
        #[arg(long)]
        calling_only: bool,
    },
    /// Unpack an XML bundle into files
    Unpack {
        /// The input XML bundle to unpack
        #[arg(default_value = "bundle.xml")]
        input: PathBuf,

        /// The destination directory
        #[arg(short, long, default_value = ".")]
        destination: PathBuf,

        /// Overwrite existing files without asking
        #[arg(short, long)]
        force: bool,
    },
    /// List files contained in a bundle
    List {
        /// The XML bundle to inspect
        #[arg(default_value = "bundle.xml")]
        input: PathBuf,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Pack {
            sources,
            output,
            force,
            calling_only,
        } => {
            // --- SAFETY CHECK 1: Output Overwrite ---
            if output.exists() && !force {
                print!(
                    "File '{}' already exists. Overwrite? [y/N]: ",
                    output.display()
                );
                io::stdout().flush()?;
                let mut input = String::new();
                io::stdin().read_line(&mut input)?;
                if !input.trim().eq_ignore_ascii_case("y") {
                    println!("Aborted.");
                    return Ok(());
                }
            }

            // --- ARGUMENT EXPANSION ---
            let mut final_paths = Vec::new();
            for s in sources {
                // Attempt to expand as a glob pattern (e.g. "*.rs")
                let paths = glob(&s)?;
                let mut found_any = false;

                for entry in paths {
                    if let Ok(path) = entry {
                        final_paths.push(path);
                        found_any = true;
                    }
                }

                // If it wasn't a glob (or matched nothing), treat as a literal path
                // This allows filenames with special glob characters to still work
                if !found_any {
                    final_paths.push(PathBuf::from(&s));
                }
            }

            if final_paths.is_empty() {
                println!("❌ Error: No matching files found.");
                return Ok(());
            }

            println!(
                "Packing {} targets into '{}'{}...",
                final_paths.len(),
                output.display(),
                if calling_only { " (calling-only)" } else { "" }
            );
            let file = std::fs::File::create(&output)?;
            pack(final_paths, file, calling_only)?;
            println!("Done! 📦");
        }
        Commands::Unpack {
            input,
            destination,
            force,
        } => {
            // --- SAFETY CHECK 2: Destination Not Empty ---
            let target_is_empty = if destination.exists() {
                destination.read_dir()?.next().is_none()
            } else {
                true
            };

            if !target_is_empty && !force {
                println!(
                    "⚠️  WARNING: Destination '{}' is NOT empty.",
                    destination.display()
                );
                println!("   Unpacking here might overwrite existing files.");
                print!("   Are you sure you want to continue? [y/N]: ");

                io::stdout().flush()?;
                let mut confirm = String::new();
                io::stdin().read_line(&mut confirm)?;

                if !confirm.trim().eq_ignore_ascii_case("y") {
                    println!("Aborted.");
                    return Ok(());
                }
            }

            let file = std::fs::File::open(&input)?;
            println!(
                "Unpacking '{}' into '{}'...",
                input.display(),
                destination.display()
            );

            // Pass '&input' as the second argument
            unpack(file, &input, destination)?;

            println!("Done! 📂");
        }
        Commands::List { input } => {
            let file = std::fs::File::open(&input)?;
            println!("Listing contents of '{}':", input.display());
            list(file)?;
        }
    }

    Ok(())
}
