use std::{path::PathBuf, process::ExitCode};

use anyhow::Result;
use clap::{Parser, Subcommand};
use vette_core::Case;

/// Evidence intake and chain of custody.
#[derive(Parser)]
#[command(name = "vette", version)]
struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a case directory
    Init {
        case: PathBuf,
        #[arg(long)]
        reference: String,
        #[arg(long)]
        title: String,
        /// Who is acting. Recorded as stated; the CLI does not authenticate it
        #[arg(long)]
        actor: String,
    },
    /// Copy a file into the case and record it
    Ingest {
        case: PathBuf,
        source: PathBuf,
        #[arg(long)]
        actor: String,
        /// SHA-256 recorded at acquisition; intake is refused if it differs
        #[arg(long)]
        sha256: Option<String>,
    },
    /// Check the ledger and re-hash all evidence
    Verify {
        case: PathBuf,
        /// Head hash you recorded earlier, outside this machine
        #[arg(long)]
        checkpoint: Option<String>,
    },
    /// Print the custody history as JSON lines
    Log { case: PathBuf },
}

fn main() -> Result<ExitCode> {
    match Args::parse().command {
        Command::Init { case, reference, title, actor } => {
            let (case, head) = Case::create(&case, &reference, &title, &actor)?;
            println!("case  {}\nhead  {}", case.id, head.hash);
        }
        Command::Ingest { case, source, actor, sha256 } => {
            let evidence = Case::open(&case)?.ingest(&source, sha256.as_deref(), &actor)?;
            println!(
                "evidence  {}\nsha256    {}\nbytes     {}\nhead      {}",
                evidence.id, evidence.digests.sha256, evidence.digests.size, evidence.head.hash
            );
        }
        Command::Verify { case, checkpoint } => {
            let report = Case::open(&case)?.verify(checkpoint.as_deref())?;
            for problem in &report.problems {
                eprintln!("FAIL  {problem}");
            }
            println!("evidence checked  {}", report.evidence_checked);
            println!("ledger entries    {}", report.head.seq + 1);
            println!("head              {}", report.head.hash);
            if checkpoint.is_none() {
                println!(
                    "note              no --checkpoint given, so a full rewrite would go unseen"
                );
            }
            if !report.problems.is_empty() {
                return Ok(ExitCode::FAILURE);
            }
        }
        Command::Log { case } => {
            for event in Case::open(&case)?.history()? {
                println!("{}", serde_json::to_string(&event)?);
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}
