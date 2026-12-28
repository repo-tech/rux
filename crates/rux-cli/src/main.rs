use clap::{Parser, Subcommand};
use rux_core::{CapabilityStatus, DoctorCheck, Platform};
use rux_hypervisor::HypervisorBackend;
use rux_platform_windows::HostComputeSystemBackend;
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
    /// Distribution catalog operations.
    Distro {
        #[command(subcommand)]
        command: DistroCommands,
    },
    /// Kernel artifact operations.
    Kernel {
        #[command(subcommand)]
        command: KernelCommands,
    },
    /// Display the public API contract.
    Api {
        #[command(subcommand)]
        command: ApiCommands,
    },
}

#[derive(Debug, Subcommand)]
enum BackendCommands {
    /// List backend implementations and availability.
    List,
    /// Show details for a backend.
    Info,
}

#[derive(Debug, Subcommand)]
enum DistroCommands {
    /// List officially sourced distributions available for future image import.
    List,
}

#[derive(Debug, Subcommand)]
enum KernelCommands {
    /// Verify a local kernel file and print its SHA-256 checksum.
    Verify {
        /// Path to the Linux kernel image.
        #[arg(long)]
        path: std::path::PathBuf,
    },
}

#[derive(Debug, Subcommand)]
enum ApiCommands {
    /// Print the versioned Rux integration contract.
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
        Commands::Distro { command } => distro(command)?,
        Commands::Kernel { command } => kernel(command)?,
        Commands::Api { command } => api(command)?,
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
                "WHP/HCS client DLLs may be present, but firmware virtualization, optional feature state, and actual VM creation are not established by this probe",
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
    let mut hcs = HostComputeSystemBackend::new();
    let hcs_capabilities = hcs.capabilities();
    let mock = rux_hypervisor::MockBackend::new();
    let mock_capabilities = mock.capabilities();

    match command {
        BackendCommands::List => {
            println!(
                "{}",
                serde_json::to_string_pretty(&[
                    whp_capabilities,
                    hcs_capabilities,
                    mock_capabilities,
                ])?
            );
        }
        BackendCommands::Info => {
            let whp_initialization = match whp.initialize() {
                Ok(()) => "probe-ready".to_string(),
                Err(error) => error.to_string(),
            };
            let hcs_initialization = match hcs.initialize() {
                Ok(()) => "probe-ready".to_string(),
                Err(error) => error.to_string(),
            };
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "windows-whp": {
                        "capabilities": whp.capabilities(),
                        "initialization": whp_initialization,
                    },
                    "windows-hcs": {
                        "capabilities": hcs.capabilities(),
                        "initialization": hcs_initialization,
                    },
                }))?
            );
        }
    }
    Ok(())
}

fn distro(command: DistroCommands) -> anyhow::Result<()> {
    match command {
        DistroCommands::List => {
            println!("{}", serde_json::to_string_pretty(&rux_distro::catalog())?);
        }
    }
    Ok(())
}

fn kernel(command: KernelCommands) -> anyhow::Result<()> {
    match command {
        KernelCommands::Verify { path } => {
            let checksum = rux_kernel::verify_kernel_file(&path)
                .map_err(|error| anyhow::anyhow!(error.to_string()))?;
            println!("path={}", path.display());
            println!("sha256={checksum}");
        }
    }
    Ok(())
}

fn api(command: ApiCommands) -> anyhow::Result<()> {
    match command {
        ApiCommands::Info => {
            println!(
                "{}",
                serde_json::to_string_pretty(&rux_api::runtime_health(
                    rux_api::HealthStatus::Degraded,
                ))?
            );
        }
    }
    Ok(())
}
