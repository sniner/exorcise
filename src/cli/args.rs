use std::path::PathBuf;

use clap::{ArgAction, Parser};

// Two shapes, one positional list:
//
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
  exorcise dirty.epub clean.epub     write a repaired copy
  exorcise -i book.epub              repair a book in place
  exorcise -i *.epub                 repair a whole shelf in place
  exorcise -n -i *.epub              report what would change, write nothing

EXIT STATUS:
  0  success (or, with --dry-run, nothing to repair)
  1  --dry-run only: at least one book needs repair
  2  error"
)]
// One bool per independent CLI flag — that's what a flag struct is.
#[allow(clippy::struct_excessive_bools)]
pub struct Cli {
    /// Books to process: `SRC DST`, or one or more files with `--in-place`.
    #[arg(value_name = "PATH", required_unless_present = "list_operations")]
    pub paths: Vec<PathBuf>,

    /// Repair the named files in place
    ///
    /// Without this flag exactly two paths are expected — a source and a
    /// destination — and the source is never touched. In-place mode writes
    /// a temporary file next to the original and renames it over the
    /// original only after it is complete, so an interrupted run cannot
    /// leave a truncated book behind. A book that needs no repair is left
    /// alone entirely, timestamp included.
    #[arg(short, long = "in-place")]
    pub in_place: bool,

    /// Report what would change without writing anything
    ///
    /// Turns the tool into a checker: exit status 1 means at least one book
    /// needs repair.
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

impl Cli {
    /// Resolve the positional arguments into jobs.
    ///
    /// # Errors
    ///
    /// Returns a message suitable for `error: {msg}` when the number of
    /// paths does not match the selected mode.
    pub fn plan(&self) -> Result<Vec<Job>, String> {
        if self.in_place {
            if self.paths.is_empty() {
                return Err("--in-place needs at least one file".to_string());
            }
            return Ok(self
                .paths
                .iter()
                .map(|source| Job {
                    source: source.clone(),
                    target: exorcise::Target::InPlace,
                })
                .collect());
        }

        match self.paths.len() {
            2 => Ok(vec![Job {
                source: self.paths[0].clone(),
                target: exorcise::Target::File(self.paths[1].clone()),
            }]),
            1 => Err(
                "expected a source and a destination; pass --in-place to repair the file itself"
                    .to_string(),
            ),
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
    fn copy_mode_needs_exactly_two_paths() {
        let jobs = parse(&["a.epub", "b.epub"]).plan().unwrap();
        assert_eq!(jobs.len(), 1);
        assert!(matches!(jobs[0].target, exorcise::Target::File(_)));

        assert!(parse(&["a.epub"]).plan().is_err());
        assert!(parse(&["a.epub", "b.epub", "c.epub"]).plan().is_err());
    }

    #[test]
    fn in_place_mode_accepts_any_number_of_files() {
        let jobs = parse(&["-i", "a.epub", "b.epub", "c.epub"]).plan().unwrap();
        assert_eq!(jobs.len(), 3);
        assert!(
            jobs.iter()
                .all(|j| matches!(j.target, exorcise::Target::InPlace))
        );
    }

    #[test]
    fn list_operations_needs_no_paths() {
        assert!(Cli::try_parse_from(["exorcise", "--list-operations"]).is_ok());
        assert!(Cli::try_parse_from(["exorcise"]).is_err());
    }
}
