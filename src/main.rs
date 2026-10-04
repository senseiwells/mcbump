mod fetcher;
mod version;
mod style;

use std::path::Path;
use std::process::ExitCode;

use anyhow::Result;
use clap::Parser;

use crate::fetcher::WebFetcher;

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    minecraft: Option<String>,

    #[arg(short = 'n', long, visible_alias = "check")]
    dry_run: bool,

    #[arg(short, long)]
    verbose: bool,
}

fn main() -> ExitCode {
    let args = Args::parse();
    println!("args: {:?}", args);
    run(&args);
    ExitCode::SUCCESS
}

fn run(args: &Args) {
    let fetcher = WebFetcher::new();

    let known = fetcher.minecraft_versions().unwrap_or_else(|error| {
        eprintln!("{} couldn't fetch Minecraft versions: {error:#}\n", style::yellow("warning: "));
        Vec::new()
    });

}

fn bump(args: &Args, dir: &Path, fetcher: &WebFetcher, known: &[String]) -> Result<()> {

    todo!()
}