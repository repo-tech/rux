use clap::{Parser, Subcommand};
use rux_core::{CapabilityStatus, DoctorCheck, Platform};
use rux_hypervisor::HypervisorBackend;
use rux_platform_windows::WindowsHypervisorPlatformBackend;
use rux_platform_windows::WindowsPlatform;

#[derive(Debug, Parser)]
#[command(name = "rux", version, about = "Rust-native Linux runtime for Windows")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Check Windows runtime prerequisites.
    Doctor,
    /// Display host and runtime information.
    Info,
    /// Display resolved configuration.
    Config,
    /// Display runtime status.
    Status,
    /// List virtualization backends.
    Backend {
        #[command(subcommand)]
        command: BackendCommands,
    },
}

#[derive(Debug, Subcommand)]
enum BackendCommands {
    /// List backend implementations and availability.
    List,
    /// Show details for a backend.
    Info,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    match cli.command {
        Commands::Doctor => doctor()?,
        Commands::Info => info()?,
        Commands::Config => config()?,
        Commands::Status => status()?,
        Commands::Backend { command } => backend(command)?,
    }
    Ok(())
}

fn doctor() -> anyhow::Result<()> {
    let platform = WindowsPlatform;
    let mut checks = Vec::new();

    match platform.capabilities() {
        Ok(capabilities) => {
            checks.push(DoctorCheck::new(
                "operating-system",
                if capabilities.os_build >= 18362 {
                    CapabilityStatus::Ready
                } else {
                    CapabilityStatus::Unsupported
                },
                format!("{} build {}", capabilities.os_name, capabilities.os_build),
            ));
            checks.push(DoctorCheck::new(
                "architecture",
                if capabilities.architecture.eq_ignore_ascii_case("AMD64") {
                    CapabilityStatus::Ready
                } else {
                    CapabilityStatus::Unsupported
                },
                capabilities.architecture,
            ));
            checks.push(DoctorCheck::new(
                "virtualization-platform",
                CapabilityStatus::RequiresElevation,
                "vmcompute.dll is present, but Windows feature activation and hypervisor state require elevated confirmation",
            ));
        }
        Err(error) => checks.push(DoctorCheck::new(
            "platform",
            CapabilityStatus::Blocked,
            error.to_string(),
        )),
    }

    println!("{}", serde_json::to_string_pretty(&checks)?);
    Ok(())
}

fn info() -> anyhow::Result<()> {
    let platform = WindowsPlatform;
    match platform.capabilities() {
        Ok(capabilities) => println!("{}", capabilities),
        Err(error) => println!("Rux platform unavailable: {error}"),
    }
    Ok(())
}

fn config() -> anyhow::Result<()> {
    let (config, path) =
        rux_config::RuxConfig::load().map_err(|error| anyhow::anyhow!(error.to_string()))?;
    println!(
        "path={}",
        path.map_or_else(
            || "(not configured)".to_string(),
            |value| value.display().to_string(),
        )
    );
    println!("{}", toml::to_string_pretty(&config)?);
    Ok(())
}

fn status() -> anyhow::Result<()> {
    let mut backend = WindowsHypervisorPlatformBackend::new();
    let capabilities = backend.capabilities();
    match backend.initialize() {
        Ok(()) => println!("status=probe-ready"),
        Err(error) => println!("status=unavailable: {error}"),
    }
    println!("vm=not-created");
    println!("backend={}", serde_json::to_string(&capabilities)?);
    Ok(())
}

fn backend(command: BackendCommands) -> anyhow::Result<()> {
    let mut whp = WindowsHypervisorPlatformBackend::new();
    let whp_capabilities = whp.capabilities();
    let mock = rux_hypervisor::MockBackend::new();
    let mock_capabilities = mock.capabilities();

    match command {
        BackendCommands::List => {
            println!(
                "{}",
                serde_json::to_string_pretty(&[whp_capabilities, mock_capabilities,])?
            );
        }
        BackendCommands::Info => {
            let initialization = match whp.initialize() {
                Ok(()) => "probe-ready".to_string(),
                Err(error) => error.to_string(),
            };
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "kind": "windows-whp",
                    "capabilities": whp.capabilities(),
                    "initialization": initialization,
                }))?
            );
        }
    }
    Ok(())
}
