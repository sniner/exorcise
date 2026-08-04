use std::path::PathBuf;

use clap::{ArgAction, Parser};

// Three shapes, one positional list:
//
//   exorcise FILE         inspect mode, a single book, writes nothing
//   exorcise SRC DST      copy mode, exactly two paths
//   exorcise -i FILE...   in-place mode, any number of books
//
// clap cannot express "arity depends on a flag", so the list is validated in
// `Cli::plan` instead. Deliberately not a doc comment: clap's derive turns
// those into the `--help` text, and this note is for maintainers.
#[derive(Parser, Debug)]
#[command(
    name = "exorcise",
    version,
    about = "Remove reader-application leftovers from EPUB files.",
    after_help = "\
EXAMPLES:
  exorcise book.epub                 report what is wrong with a book
  exorcise dirty.epub clean.epub     write a repaired copy
  exorcise -i book.epub              repair a book in place
  exorcise -i *.epub                 repair a whole shelf in place
  exorcise -n -i *.epub              report what would change, write nothing

EXIT STATUS:
  0  success (or, when nothing is written, nothing to repair)
  1  reporting only: at least one book needs repair
  2  error"
)]
// One bool per independent CLI flag — that's what a flag struct is.
#[allow(clippy::struct_excessive_bools)]
pub struct Cli {
    /// Books to process: one `FILE` to inspect it, `SRC DST` to write a
    /// repaired copy, or any number of files with `--in-place`.
    #[arg(value_name = "PATH", required_unless_present = "list_operations")]
    pub paths: Vec<PathBuf>,

    /// Repair the named files in place
    ///
    /// This is the only way to have a book overwritten: without it a lone
    /// file is merely inspected, and two paths mean a source and a
    /// destination, with the source never touched. In-place mode writes
    /// a temporary file next to the original and renames it over the
    /// original only after it is complete, so an interrupted run cannot
    /// leave a truncated book behind. A book that needs no repair is left
    /// alone entirely, timestamp included.
    #[arg(short, long = "in-place")]
    pub in_place: bool,

    /// Report what would change without writing anything
    ///
    /// Turns the tool into a checker: exit status 1 means at least one book
    /// needs repair. Implied when a single file is named without a
    /// destination.
    #[arg(short = 'n', long = "dry-run")]
    pub dry_run: bool,

    /// Overwrite the destination file if it already exists
    #[arg(short, long)]
    pub force: bool,

    /// Emit the run report as JSON on stdout
    #[arg(long)]
    pub json: bool,

    /// List the repair operations and exit
    #[arg(long = "list-operations")]
    pub list_operations: bool,

    /// Increase verbosity (-v info, -vv debug, -vvv trace)
    #[arg(short, long, action = ArgAction::Count)]
    pub verbose: u8,

    /// Suppress the per-file status lines; report only errors
    #[arg(short, long, conflicts_with = "verbose")]
    pub quiet: bool,
}

/// One unit of work: a source book and where its repaired form should go.
#[derive(Debug, Clone)]
pub struct Job {
    pub source: PathBuf,
    pub target: exorcise::Target,
}

/// What a command line amounts to: the work, and whether it may write.
#[derive(Debug, Clone)]
pub struct Plan {
    pub jobs: Vec<Job>,
    /// `--dry-run`, or inspect mode, which never writes either.
    pub dry_run: bool,
}

impl Cli {
    /// Resolve the positional arguments into a plan.
    ///
    /// # Errors
    ///
    /// Returns a message suitable for `error: {msg}` when the number of
    /// paths does not match the selected mode.
    pub fn plan(&self) -> Result<Plan, String> {
        if self.in_place {
            if self.paths.is_empty() {
                return Err("--in-place needs at least one file".to_string());
            }
            return Ok(Plan {
                jobs: self
                    .paths
                    .iter()
                    .map(|source| Job {
                        source: source.clone(),
                        target: exorcise::Target::InPlace,
                    })
                    .collect(),
                dry_run: self.dry_run,
            });
        }

        match self.paths.len() {
            // A lone book names no destination and did not ask for
            // `--in-place`, so there is only one thing it can sensibly mean:
            // tell me what is wrong with this file. Nothing is written, which
            // makes it the same run as `-n -i FILE` — including the exit
            // status, so it works as a check in a script.
            1 => Ok(Plan {
                jobs: vec![Job {
                    source: self.paths[0].clone(),
                    target: exorcise::Target::InPlace,
                }],
                dry_run: true,
            }),
            2 => Ok(Plan {
                jobs: vec![Job {
                    source: self.paths[0].clone(),
                    target: exorcise::Target::File(self.paths[1].clone()),
                }],
                dry_run: self.dry_run,
            }),
            // Three or more paths cannot be a shelf, because two of them
            // already mean SRC DST — and guessing wrong would overwrite a
            // book.
            n => Err(format!(
                "expected exactly 2 paths (source and destination), got {n}; \
                 pass --in-place to repair several files at once"
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    fn parse(args: &[&str]) -> Cli {
        Cli::try_parse_from(std::iter::once("exorcise").chain(args.iter().copied())).unwrap()
    }

    #[test]
    fn copy_mode_takes_exactly_two_paths() {
        let plan = parse(&["a.epub", "b.epub"]).plan().unwrap();
        assert_eq!(plan.jobs.len(), 1);
        assert!(matches!(plan.jobs[0].target, exorcise::Target::File(_)));
        assert!(!plan.dry_run);

        assert!(parse(&["a.epub", "b.epub", "c.epub"]).plan().is_err());
    }

    #[test]
    fn a_single_path_inspects_it() {
        let plan = parse(&["a.epub"]).plan().unwrap();
        assert_eq!(plan.jobs.len(), 1);
        assert!(matches!(plan.jobs[0].target, exorcise::Target::InPlace));
        assert!(plan.dry_run, "inspecting must never write");

        // The same run, spelled out.
        assert!(parse(&["-n", "a.epub"]).plan().unwrap().dry_run);
    }

    #[test]
    fn in_place_mode_accepts_any_number_of_files() {
        let plan = parse(&["-i", "a.epub", "b.epub", "c.epub"]).plan().unwrap();
        assert_eq!(plan.jobs.len(), 3);
        assert!(
            plan.jobs
                .iter()
                .all(|j| matches!(j.target, exorcise::Target::InPlace))
        );
        assert!(!plan.dry_run);
    }

    #[test]
    fn list_operations_needs_no_paths() {
        assert!(Cli::try_parse_from(["exorcise", "--list-operations"]).is_ok());
        assert!(Cli::try_parse_from(["exorcise"]).is_err());
    }
}
