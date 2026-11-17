use clap::{Parser, Subcommand};
use engineer_core::{parse_urdf_file, Project};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "engineer", about = "Engineer CLI")]
struct Cli {
    #[command(subcommand)]
    cmd: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Project { #[command(subcommand)] sub: ProjectCmd },
    Robot { #[command(subcommand)] sub: RobotCmd },
    Build { #[arg(long)] language: String },
    Simulation { #[command(subcommand)] sub: SimCmd },
}

#[derive(Subcommand)]
enum ProjectCmd {
    Create { name: String, #[arg(default_value = ".")] path: PathBuf },
    Validate { path: PathBuf },
    Inspect { path: PathBuf },
}

#[derive(Subcommand)]
enum RobotCmd {
    Import { file: PathBuf },
    Inspect { file: PathBuf },
}

#[derive(Subcommand)]
enum SimCmd {
    Run { project: PathBuf },
    Validate { project: PathBuf },
}

fn main() {
    let cli = Cli::parse();
    match cli.cmd {
        Commands::Project { sub } => match sub {
            ProjectCmd::Create { name, path } => {
                let mut p = path.clone(); p.push(format!("{}.eng", name));
                let proj = Project::new(&name);
                match proj.save(p.to_str().unwrap()) { Ok(_) => println!("Created project {}", name), Err(e) => eprintln!("Error: {}", e) }
            }
            ProjectCmd::Validate { path } => {
                match Project::load(path.to_str().unwrap()) {
                    Ok(p) => { println!("Project {} OK", p.name); println!("appearance: {} {}", p.appearance.mode, p.appearance.accent); }
                    Err(e) => { eprintln!("Invalid project: {}", e); std::process::exit(1); }
                }
            }
            ProjectCmd::Inspect { path } => {
                match Project::load(path.to_str().unwrap()) {
                    Ok(p) => println!("{}", serde_json::to_string_pretty(&p).unwrap()),
                    Err(e) => { eprintln!("Error: {}", e); std::process::exit(1); }
                }
            }
        },
        Commands::Robot { sub } => match sub {
            RobotCmd::Import { file } => {
                match parse_urdf_file(file.to_str().unwrap_or("")) {
                    Ok(r) => { println!("Imported robot {} ({} links, {} joints)", r.name, r.links.len(), r.joints.len()); }
                    Err(e) => { eprintln!("Error: {}", e); std::process::exit(1); }
                }
            }
            RobotCmd::Inspect { file } => {
                match parse_urdf_file(file.to_str().unwrap_or("")) {
                    Ok(r) => {
                        println!("Robot: {}", r.name);
                        for l in &r.links { println!("  Link: {} ({} visuals)", l.name, l.visuals.len()); }
                        for j in &r.joints { println!("  Joint: {} {} [{}..{}]", j.name, j.joint_type, j.lower, j.upper); }
                    }
                    Err(e) => { eprintln!("Error: {}", e); std::process::exit(1); }
                }
            }
        },
        Commands::Build { language } => {
            println!("Build requested for {}", language);
        }
        Commands::Simulation { sub } => match sub {
            SimCmd::Run { project: _ } => { println!("Headless simulation not yet implemented"); }
            SimCmd::Validate { project } => {
                match Project::load(project.to_str().unwrap()) { Ok(p) => println!("Project {} valid", p.name), Err(e) => { eprintln!("{}", e); std::process::exit(1); } }
            }
        },
    }
}
