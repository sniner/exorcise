use std::io::{self, Write};
use std::process;

use clap::Parser;
use tracing_subscriber::EnvFilter;

mod cli;

use cli::args::Cli;
use cli::output::{emit_json, emit_json_error, render_operations, render_report};

use exorcise::{RepairOptions, RunReport, default_operations, repair};

// 0 = success, 1 = "there is something to fix" (only meaningful for a run
// that wrote nothing: --dry-run, or inspecting a single book), 2 = error.
// Repairing successfully is a success, so a plain `exorcise -i *.epub` exits
// 0 whether or not it changed anything.
const EXIT_OK: i32 = 0;
const EXIT_NEEDS_REPAIR: i32 = 1;
const EXIT_ERROR: i32 = 2;

fn main() {
    let cli = Cli::parse();
    init_tracing(cli.verbose, cli.quiet);

    match run(&cli) {
        Ok(code) => process::exit(code),
        Err(e) => {
            if cli.json {
                emit_json_error(&format!("{e:#}"));
            } else {
                eprintln!("error: {e:#}");
            }
            process::exit(EXIT_ERROR);
        }
    }
}

fn init_tracing(verbose: u8, quiet: bool) {
    let level = if quiet {
        "error"
    } else {
        match verbose {
            0 => "warn",
            1 => "info",
            2 => "debug",
            _ => "trace",
        }
    };
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(level));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .with_writer(std::io::stderr)
        .try_init();
}

fn run(cli: &Cli) -> anyhow::Result<i32> {
    let operations = default_operations();

    let stdout = io::stdout();
    let mut stdout = stdout.lock();

    if cli.list_operations {
        render_operations(&mut stdout, &operations)?;
        return Ok(EXIT_OK);
    }

    // Whether anything may be written is the plan's call, not the flag's: a
    // single path without a destination is an inspection.
    let plan = cli.plan().map_err(|e| anyhow::anyhow!(e))?;
    let options = RepairOptions {
        dry_run: plan.dry_run,
        force: cli.force,
    };

    // One bad book among many must not abort the rest of the shelf, so
    // failures are collected and reported at the end.
    let mut reports = Vec::with_capacity(plan.jobs.len());
    let mut failed = false;

    for job in &plan.jobs {
        match repair(&job.source, &job.target, &operations, options) {
            Ok(report) => {
                if !cli.json && !cli.quiet {
                    render_report(&mut stdout, &report, plan.dry_run)?;
                }
                reports.push(report);
            }
            Err(e) => {
                failed = true;
                if cli.json {
                    tracing::error!("{e}");
                } else {
                    eprintln!("error: {e}");
                }
            }
        }
    }

    let run_report = RunReport {
        dry_run: plan.dry_run,
        reports,
    };
    if cli.json {
        emit_json(&mut stdout, &run_report)?;
    }
    stdout.flush()?;

    if failed {
        return Ok(EXIT_ERROR);
    }
    // Only a run that wrote nothing distinguishes "found something" from
    // "did something"; a real run that repaired a book succeeded.
    if plan.dry_run && run_report.any_findings() {
        return Ok(EXIT_NEEDS_REPAIR);
    }
    Ok(EXIT_OK)
}
