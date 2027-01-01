use clap::{Parser, Subcommand, ValueEnum};
use rux_core::{CapabilityStatus, DoctorCheck, Platform};
use rux_hypervisor::{
    HypervisorBackend, VmConfig, DEFAULT_GUEST_CPUS, DEFAULT_GUEST_MEMORY_MB,
    DEFAULT_SHUTDOWN_TIMEOUT_SECONDS, DEFAULT_STARTUP_TIMEOUT_SECONDS,
};
use rux_platform_windows::WindowsHypervisorPlatformBackend;
use rux_platform_windows::WindowsPlatform;
use rux_platform_windows::{HcsSerialListener, HostComputeSystemBackend};
use std::io::Write;
use std::time::Duration;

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
    /// Run a Linux direct-boot guest with a serial shell.
    Guest {
        #[command(subcommand)]
        command: GuestCommands,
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
    /// Manage the boot artifact cache.
    Cache {
        #[command(subcommand)]
        command: CacheCommands,
    },
    /// Manage optional Windows Explorer context menu integration.
    Explorer {
        #[command(subcommand)]
        command: ExplorerCommands,
    },
    /// Translate a Windows path to its guest mount path (/mnt/<drive>/...).
    Path {
        /// Windows drive-letter path (for example C:\Projects\demo).
        path: String,
    },
    /// List available guest environments.
    List,
    /// Inspect resource allocation limits and profiles.
    Resource {
        #[command(subcommand)]
        command: ResourceCommands,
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
enum GuestCommands {
    /// Boot a supplied Linux kernel/initramfs and run a command, interactive shell, or persistent host.
    Run {
        /// Linux kernel image accepted by HCS LinuxKernelDirect.
        #[arg(long)]
        kernel: std::path::PathBuf,
        /// Initramfs containing a Linux guest and the Rux serial-ready marker.
        #[arg(long)]
        initrd: std::path::PathBuf,
        /// Optional preformatted ext4 VHDX, mounted at /mnt/rux-data in Linux.
        #[arg(long)]
        data_disk: Option<std::path::PathBuf>,
        /// Unique HCS VM name.
        #[arg(long)]
        name: String,
        /// Optional command to execute instead of starting an interactive shell.
        #[arg(long)]
        command: Option<String>,
        /// Keep the serial console attached interactively.
        #[arg(long, default_value_t = false)]
        interactive: bool,
        /// Keep the guest running after boot and serve `rux guest exec/stop` over a local named pipe.
        #[arg(long, default_value_t = false)]
        keep_alive: bool,
        /// Number of virtual CPUs.
        #[arg(long, default_value_t = DEFAULT_GUEST_CPUS)]
        cpus: u32,
        /// Guest memory in MiB (256..=2048).
        #[arg(long, default_value_t = DEFAULT_GUEST_MEMORY_MB)]
        memory_mb: u32,
        /// Deadline for console connection and guest readiness.
        #[arg(long, default_value_t = DEFAULT_STARTUP_TIMEOUT_SECONDS)]
        timeout_seconds: u64,
        /// Deadline for graceful shutdown and forced termination fallback.
        #[arg(long, default_value_t = DEFAULT_SHUTDOWN_TIMEOUT_SECONDS)]
        shutdown_timeout_seconds: u64,
    },
    /// List registered persistent guests.
    List,
    /// Execute a command inside a running persistent guest.
    Exec {
        /// Name of the running guest.
        name: String,
        /// Command timeout in seconds.
        #[arg(long, default_value_t = DEFAULT_STARTUP_TIMEOUT_SECONDS)]
        timeout_seconds: u64,
        /// Command and arguments to run inside the guest.
        #[arg(last = true, required = true)]
        command: Vec<String>,
    },
    /// Gracefully stop a running persistent guest.
    Stop {
        /// Name of the running guest.
        name: String,
        /// Shutdown timeout in seconds.
        #[arg(long, default_value_t = DEFAULT_SHUTDOWN_TIMEOUT_SECONDS)]
        timeout_seconds: u64,
    },
    /// Restart a registered persistent guest using its recorded configuration.
    Restart {
        /// Name of the guest to restart.
        name: String,
        /// Shutdown timeout in seconds.
        #[arg(long, default_value_t = DEFAULT_SHUTDOWN_TIMEOUT_SECONDS)]
        timeout_seconds: u64,
    },
}

#[derive(Debug, Subcommand)]
enum KernelCommands {
    /// Verify a local kernel file and print its SHA-256 checksum.
    Verify {
        /// Path to the Linux kernel image.
        #[arg(long)]
        path: std::path::PathBuf,
    },
    /// Build a systemd-based initramfs from a verified Ubuntu rootfs archive.
    BuildUbuntuInitrd {
        /// Ubuntu root filesystem tar.gz archive.
        #[arg(long)]
        rootfs: std::path::PathBuf,
        /// Independently obtained SHA-256 for the rootfs archive.
        #[arg(long)]
        sha256: String,
        /// New initramfs output path (must not already exist).
        #[arg(long)]
        output: std::path::PathBuf,
        /// Contents profile. Low-memory omits docs, rebuildable apt caches, and udev hardware data.
        #[arg(long, value_enum, default_value = "standard")]
        profile: InitramfsProfileArg,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum InitramfsProfileArg {
    Standard,
    LowMemory,
}

impl InitramfsProfileArg {
    fn cache_suffix(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::LowMemory => "low-memory",
        }
    }

    fn builder_profile(self) -> rux_kernel::InitramfsProfile {
        match self {
            Self::Standard => rux_kernel::InitramfsProfile::Standard,
            Self::LowMemory => rux_kernel::InitramfsProfile::LowMemory,
        }
    }
}

#[derive(Debug, Subcommand)]
enum ApiCommands {
    /// Print the versioned Rux integration contract.
    Info,
}

#[derive(Debug, Subcommand)]
enum CacheCommands {
    /// Show boot artifact cache location, entry count, size, and hit/miss stats.
    Status,
    /// Print boot artifact cache hit/miss and time-saved counters as JSON.
    Stats,
    /// Delete cached initramfs artifacts and reset cache counters.
    Clear,
    /// Verify SHA-256 integrity of every cached artifact.
    Verify,
    /// Evict oldest cached artifacts until total size fits within budget.
    Clean {
        /// Optional maximum cache size in MiB (defaults to runtime.cache_max_mb).
        #[arg(long)]
        max_mb: Option<u64>,
    },
}

#[derive(Debug, Subcommand)]
enum ExplorerCommands {
    /// Register per-user 'Open in Rux' context menu entries in HKCU.
    Install,
    /// Remove only Rux's own 'Open in Rux' context menu entries from HKCU.
    Uninstall,
    /// Show whether 'Open in Rux' context menu entries are registered.
    Status,
}

#[derive(Debug, Subcommand)]
enum ResourceCommands {
    /// Show active runtime resource limits as JSON.
    Status,
    /// List available resource allocation profiles as JSON.
    Profiles,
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
        Commands::Guest { command } => guest(command)?,
        Commands::Kernel { command } => kernel(command)?,
        Commands::Api { command } => api(command)?,
        Commands::Cache { command } => cache(command)?,
        Commands::Explorer { command } => explorer(command)?,
        Commands::Path { path } => translate_path(&path)?,
        Commands::List => list_environments()?,
        Commands::Resource { command } => resource(command)?,
    }
    Ok(())
}

fn guest(command: GuestCommands) -> anyhow::Result<()> {
    match command {
        GuestCommands::Run {
            kernel,
            initrd,
            data_disk,
            name,
            command,
            interactive,
            keep_alive,
            cpus,
            memory_mb,
            timeout_seconds,
            shutdown_timeout_seconds,
        } => run_guest(GuestRunOptions {
            kernel,
            initrd,
            data_disk,
            name,
            command,
            interactive,
            keep_alive,
            cpus,
            memory_mb,
            timeout_seconds,
            shutdown_timeout_seconds,
        }),
        GuestCommands::List => guest_list(),
        GuestCommands::Exec {
            name,
            timeout_seconds,
            command,
        } => guest_exec(&name, &command.join(" "), timeout_seconds),
        GuestCommands::Stop {
            name,
            timeout_seconds,
        } => guest_stop(&name, timeout_seconds),
        GuestCommands::Restart {
            name,
            timeout_seconds,
        } => guest_restart(&name, timeout_seconds),
    }
}

struct GuestRunOptions {
    kernel: std::path::PathBuf,
    initrd: std::path::PathBuf,
    data_disk: Option<std::path::PathBuf>,
    name: String,
    command: Option<String>,
    interactive: bool,
    keep_alive: bool,
    cpus: u32,
    memory_mb: u32,
    timeout_seconds: u64,
    shutdown_timeout_seconds: u64,
}

fn run_guest(options: GuestRunOptions) -> anyhow::Result<()> {
    let GuestRunOptions {
        kernel,
        initrd,
        data_disk,
        name,
        command,
        interactive,
        keep_alive,
        cpus,
        memory_mb,
        timeout_seconds,
        shutdown_timeout_seconds,
    } = options;
    if timeout_seconds == 0 || timeout_seconds > 3600 {
        anyhow::bail!("--timeout-seconds must be between 1 and 3600");
    }
    if shutdown_timeout_seconds == 0 || shutdown_timeout_seconds > 300 {
        anyhow::bail!("--shutdown-timeout-seconds must be between 1 and 300");
    }
    let boot_started = std::time::Instant::now();
    let startup_deadline = boot_started + Duration::from_secs(timeout_seconds);
    let pipe_path = std::path::PathBuf::from(format!(
        r"\\.\pipe\rux-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    let listener = HcsSerialListener::bind(&pipe_path)?;
    let mut backend = HostComputeSystemBackend::new();
    backend
        .initialize()
        .map_err(|error| anyhow::anyhow!("could not initialize the HCS backend: {error}"))?;
    let config = VmConfig {
        name: name.clone(),
        cpus,
        memory_mb,
        boot_disk_path: None,
        data_disk_path: data_disk.clone(),
        kernel_path: Some(kernel.clone()),
        initrd_path: Some(initrd.clone()),
        kernel_cmdline: None,
        console_pipe_path: Some(pipe_path),
    };
    backend
        .create_vm_with_timeout(config, remaining_until(startup_deadline)?)
        .map_err(|error| anyhow::anyhow!("could not create HCS guest '{name}': {error}"))?;

    let start_result = remaining_until(startup_deadline).and_then(|remaining| {
        backend
            .start_vm_with_timeout(&name, remaining)
            .map_err(anyhow::Error::from)
    });
    let registry = rux_hypervisor::GuestRegistry::open_default();
    let mut requested_graceful = false;
    let session_result = match start_result {
        Ok(_) => {
            let result = (|| {
                let mut console = listener.accept(remaining_until(startup_deadline)?)?;
                let serial_log = serial_log_path(&name);
                console.capture_to(&serial_log)?;
                eprintln!("serial_log={}", serial_log.display());
                let boot_log = console.wait_ready(remaining_until(startup_deadline)?)?;
                eprintln!(
                    "guest_ready_after_ms={}",
                    boot_started.elapsed().as_millis()
                );
                if !boot_log.is_empty() {
                    eprint!("{}", String::from_utf8_lossy(&boot_log));
                }
                if keep_alive {
                    let idle_shutdown_seconds = rux_config::RuxConfig::load()
                        .map(|(cfg, _)| cfg.runtime.idle_shutdown_seconds)
                        .unwrap_or(300);
                    let ctl_pipe = rux_hypervisor::control_pipe_path(&name);
                    let record = rux_hypervisor::GuestRecord {
                        name: name.clone(),
                        pid: std::process::id(),
                        control_pipe: ctl_pipe.clone(),
                        kernel_path: kernel.clone(),
                        initrd_path: initrd.clone(),
                        data_disk_path: data_disk.clone(),
                        cpus,
                        memory_mb,
                        state: rux_hypervisor::VmState::Running,
                        started_at_epoch_s: rux_hypervisor::now_epoch_seconds(),
                        shutdown_mode: None,
                        idle_shutdown_seconds,
                    };
                    registry.save(&record)?;
                    eprintln!("guest_persistent=true control_pipe={}", ctl_pipe.display());
                    let serve_result = serve_guest_control(
                        &ctl_pipe,
                        &record,
                        &mut console,
                        &mut requested_graceful,
                    );
                    let _ = registry.remove(&name);
                    serve_result
                } else if let Some(command) = command {
                    let output = console.execute(&command, Duration::from_secs(timeout_seconds))?;
                    std::io::stdout().lock().write_all(&output.stdout)?;
                    if output.exit_code != 0 {
                        anyhow::bail!("guest command exited with status {}", output.exit_code);
                    }
                    Ok(())
                } else {
                    let _ = interactive;
                    console.interactive().map_err(anyhow::Error::from)
                }
            })();
            result
        }
        Err(error) => Err(anyhow::anyhow!(
            "could not start HCS guest '{name}': {error}"
        )),
    };

    let mut cleanup_errors = Vec::new();
    if matches!(backend.status(&name), Ok(rux_hypervisor::VmState::Running)) {
        let shutdown_started = std::time::Instant::now();
        if let Err(error) =
            backend.stop_vm_with_timeout(&name, Duration::from_secs(shutdown_timeout_seconds))
        {
            cleanup_errors.push(format!("stop failed: {error}"));
        } else {
            let mode = if requested_graceful {
                rux_hypervisor::ShutdownMode::GuestGraceful
            } else {
                rux_hypervisor::ShutdownMode::HcsForced
            };
            eprintln!(
                "shutdown_mode={mode} guest_shutdown_after_ms={}",
                shutdown_started.elapsed().as_millis()
            );
        }
    }
    if let Err(error) = backend.delete_vm(&name) {
        cleanup_errors.push(format!("delete failed: {error}"));
    }

    match (session_result, cleanup_errors.is_empty()) {
        (Ok(()), true) => Ok(()),
        (Ok(()), false) => anyhow::bail!(
            "guest session completed, but cleanup failed: {}",
            cleanup_errors.join("; ")
        ),
        (Err(error), true) => Err(error),
        (Err(error), false) => Err(anyhow::anyhow!(
            "{error}; cleanup also failed: {}",
            cleanup_errors.join("; ")
        )),
    }
}

fn remaining_until(deadline: std::time::Instant) -> anyhow::Result<Duration> {
    let remaining = deadline.saturating_duration_since(std::time::Instant::now());
    if remaining.is_zero() {
        anyhow::bail!("guest did not become ready before --timeout-seconds expired");
    }
    Ok(remaining)
}

fn serial_log_path(name: &str) -> std::path::PathBuf {
    let safe_name: String = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                character
            } else {
                '_'
            }
        })
        .collect();
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "rux-guest-{safe_name}-{}-{timestamp}.serial.log",
        std::process::id()
    ))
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
        KernelCommands::BuildUbuntuInitrd {
            rootfs,
            sha256,
            output,
            profile,
        } => {
            let builder_version = format!(
                "{}-{}",
                rux_kernel::INITRAMFS_BUILDER_VERSION,
                profile.cache_suffix()
            );
            let cache = rux_kernel::BootArtifactCache::open_default()?;
            if let Some(hit) = cache.lookup(&sha256, &builder_version)? {
                if output.exists() {
                    anyhow::bail!(
                        "output path {} already exists; refusing to overwrite",
                        output.display()
                    );
                }
                std::fs::copy(&hit.path, &output)?;
                let artifact = rux_kernel::inspect_initramfs(&output)?;
                if !artifact.sha256.eq_ignore_ascii_case(&hit.initramfs_sha256) {
                    let cleanup = match std::fs::remove_file(&output) {
                        Ok(()) => "copied output removed".to_owned(),
                        Err(error) => format!("could not remove copied output: {error}"),
                    };
                    anyhow::bail!(
                        "cached initramfs copy checksum mismatch: expected {}, got {}; {cleanup}",
                        hit.initramfs_sha256,
                        artifact.sha256
                    );
                }
                println!(
                    "cache_hit=true estimated_build_ms_saved={}",
                    hit.build_duration_ms
                );
                println!("profile={}", profile.cache_suffix());
                println!(
                    "Restored cached initramfs to {} (source SHA-256: {})",
                    output.display(),
                    hit.rootfs_sha256
                );
                print_initramfs_artifact_info(&artifact);
                return Ok(());
            }
            let started = std::time::Instant::now();
            let info = rux_kernel::build_ubuntu_initramfs_with_profile(
                &rootfs,
                &sha256,
                &output,
                profile.builder_profile(),
            )?;
            let build_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            let artifact = rux_kernel::inspect_initramfs(&output)?;
            if let Err(error) = cache.store(&info.sha256, &builder_version, &output, build_ms) {
                eprintln!("warning: could not store initramfs in cache: {error}");
            }
            println!("cache_hit=false build_duration_ms={build_ms}");
            println!("profile={}", profile.cache_suffix());
            println!(
                "Ubuntu {} initramfs profile={} built at {} (source SHA-256: {})",
                info.version,
                profile.cache_suffix(),
                output.display(),
                info.sha256
            );
            print_initramfs_artifact_info(&artifact);
            println!("Checksum validation does not establish artifact provenance.");
        }
    }
    Ok(())
}

fn print_initramfs_artifact_info(info: &rux_kernel::InitramfsArtifactInfo) {
    println!("initramfs_sha256={}", info.sha256);
    println!("compressed_size_bytes={}", info.compressed_size_bytes);
    println!("uncompressed_size_bytes={}", info.uncompressed_size_bytes);
}

fn api(command: ApiCommands) -> anyhow::Result<()> {
    match command {
        ApiCommands::Info => {
            println!(
                "{}",
                serde_json::to_string_pretty(&rux_api::integration_contract(
                    rux_api::HealthStatus::Degraded,
                ))?
            );
        }
    }
    Ok(())
}

fn cache(command: CacheCommands) -> anyhow::Result<()> {
    let cache = rux_kernel::BootArtifactCache::open_default()?;
    match command {
        CacheCommands::Status => {
            let status = cache.status()?;
            println!("{}", serde_json::to_string_pretty(&status)?);
        }
        CacheCommands::Stats => {
            let status = cache.status()?;
            println!("{}", serde_json::to_string_pretty(&status.stats)?);
        }
        CacheCommands::Clear => {
            let removed = cache.clear()?;
            println!("removed_entries={removed}");
            println!("cache_dir={}", cache.root().display());
        }
        CacheCommands::Verify => {
            let report = cache.verify()?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        CacheCommands::Clean { max_mb } => {
            let limit_mb = match max_mb {
                Some(value) => value,
                None => rux_config::RuxConfig::load()?.0.runtime.cache_max_mb,
            };
            let max_bytes = limit_mb.saturating_mul(1024 * 1024);
            let evicted = cache.clean(max_bytes)?;
            println!("evicted_entries={evicted}");
            println!("max_mb={limit_mb}");
        }
    }
    Ok(())
}

fn explorer(command: ExplorerCommands) -> anyhow::Result<()> {
    match command {
        ExplorerCommands::Install => {
            let exe = std::env::current_exe()?;
            rux_platform_windows::install_explorer_menu(&exe)?;
            println!("installed=true");
            println!("executable={}", exe.display());
            println!("scope=HKCU (no administrator privileges required)");
        }
        ExplorerCommands::Uninstall => {
            rux_platform_windows::uninstall_explorer_menu()?;
            println!("installed=false");
        }
        ExplorerCommands::Status => {
            let status = rux_platform_windows::explorer_menu_status()?;
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "folder_entry_registered": status.folder_entry_registered,
                    "background_entry_registered": status.background_entry_registered,
                    "command": status.command,
                }))?
            );
        }
    }
    Ok(())
}

fn translate_path(input: &str) -> anyhow::Result<()> {
    let mapped = rux_core::MappedPath::from_windows(input)?;
    println!("{}", mapped.linux);
    Ok(())
}

fn resource(command: ResourceCommands) -> anyhow::Result<()> {
    let (cfg, path) = rux_config::RuxConfig::load()?;
    match command {
        ResourceCommands::Status => {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "config_path": path,
                    "runtime": cfg.runtime,
                }))?
            );
        }
        ResourceCommands::Profiles => {
            let profiles = serde_json::json!({
                "minimal": rux_config::ResourceProfile::Minimal.apply(&cfg.runtime),
                "balanced": rux_config::ResourceProfile::Balanced.apply(&cfg.runtime),
                "performance": rux_config::ResourceProfile::Performance.apply(&cfg.runtime),
                "custom": rux_config::ResourceProfile::Custom.apply(&cfg.runtime),
            });
            println!("{}", serde_json::to_string_pretty(&profiles)?);
        }
    }
    Ok(())
}

fn list_environments() -> anyhow::Result<()> {
    let registry = rux_hypervisor::GuestRegistry::open_default();
    let active_guests = registry.list()?;
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "active_guests": active_guests,
            "catalog": rux_distro::catalog(),
        }))?
    );
    Ok(())
}

fn guest_list() -> anyhow::Result<()> {
    let registry = rux_hypervisor::GuestRegistry::open_default();
    let records = registry.list()?;
    println!("{}", serde_json::to_string_pretty(&records)?);
    Ok(())
}

fn guest_exec(name: &str, command: &str, timeout_seconds: u64) -> anyhow::Result<()> {
    let registry = rux_hypervisor::GuestRegistry::open_default();
    let record = registry
        .load(name)?
        .ok_or_else(|| anyhow::anyhow!("no running persistent guest named '{name}' found"))?;
    let request = rux_hypervisor::GuestControlRequest::Exec {
        command: command.to_owned(),
        timeout_seconds,
    };
    let response = send_guest_control(&record.control_pipe, &request)?;
    match response {
        rux_hypervisor::GuestControlResponse::ExecResult { stdout, exit_code } => {
            print!("{stdout}");
            if exit_code != 0 {
                std::process::exit(exit_code);
            }
            Ok(())
        }
        rux_hypervisor::GuestControlResponse::Error { message } => anyhow::bail!("{message}"),
        other => anyhow::bail!("unexpected control response: {other:?}"),
    }
}

fn guest_stop(name: &str, timeout_seconds: u64) -> anyhow::Result<()> {
    let registry = rux_hypervisor::GuestRegistry::open_default();
    let record = registry
        .load(name)?
        .ok_or_else(|| anyhow::anyhow!("no running persistent guest named '{name}' found"))?;
    let request = rux_hypervisor::GuestControlRequest::Stop { timeout_seconds };
    let response = send_guest_control(&record.control_pipe, &request)?;
    match response {
        rux_hypervisor::GuestControlResponse::Stopped {
            shutdown_mode,
            elapsed_ms,
        } => {
            println!("guest={name} shutdown_mode={shutdown_mode} elapsed_ms={elapsed_ms}");
            Ok(())
        }
        rux_hypervisor::GuestControlResponse::Error { message } => anyhow::bail!("{message}"),
        other => anyhow::bail!("unexpected control response: {other:?}"),
    }
}

fn guest_restart(name: &str, timeout_seconds: u64) -> anyhow::Result<()> {
    let registry = rux_hypervisor::GuestRegistry::open_default();
    let record = registry
        .load(name)?
        .ok_or_else(|| anyhow::anyhow!("no registered guest named '{name}' found"))?;
    guest_stop(name, timeout_seconds).map_err(|error| {
        anyhow::anyhow!("could not stop guest '{name}' before restart: {error}")
    })?;
    run_guest(restart_options(record, timeout_seconds))
}

fn restart_options(record: rux_hypervisor::GuestRecord, timeout_seconds: u64) -> GuestRunOptions {
    GuestRunOptions {
        kernel: record.kernel_path,
        initrd: record.initrd_path,
        data_disk: record.data_disk_path,
        name: record.name,
        command: None,
        interactive: false,
        keep_alive: true,
        cpus: record.cpus,
        memory_mb: record.memory_mb,
        timeout_seconds: DEFAULT_STARTUP_TIMEOUT_SECONDS,
        shutdown_timeout_seconds: timeout_seconds,
    }
}

fn serve_guest_control(
    pipe_path: &std::path::Path,
    record: &rux_hypervisor::GuestRecord,
    console: &mut rux_platform_windows::HcsSerialConsole,
    requested_graceful: &mut bool,
) -> anyhow::Result<()> {
    #[cfg(windows)]
    {
        use std::io::{BufRead, BufReader};
        let mut last_activity = std::time::Instant::now();
        let idle_limit = Duration::from_secs(record.idle_shutdown_seconds);
        loop {
            if last_activity.elapsed() >= idle_limit {
                eprintln!(
                    "guest_idle_shutdown_after_s={}",
                    record.idle_shutdown_seconds
                );
                let _ = console.request_graceful_poweroff();
                *requested_graceful = true;
                return Ok(());
            }
            let listener = rux_platform_windows::HcsSerialListener::bind(pipe_path)?;
            let client_pipe = match listener.accept_raw(Duration::from_secs(1)) {
                Ok(pipe) => pipe,
                Err(_) => continue,
            };
            let mut reader = BufReader::new(client_pipe.try_clone()?);
            let mut writer = client_pipe;
            let mut line = String::new();
            let _ = reader.read_line(&mut line);
            last_activity = std::time::Instant::now();
            if line.trim().is_empty() {
                continue;
            }
            let request: rux_hypervisor::GuestControlRequest = match serde_json::from_str(&line) {
                Ok(req) => req,
                Err(error) => {
                    let resp = rux_hypervisor::GuestControlResponse::Error {
                        message: format!("invalid control request: {error}"),
                    };
                    let _ = writeln!(writer, "{}", serde_json::to_string(&resp)?);
                    let _ = writer.flush();
                    continue;
                }
            };
            let response = match request {
                rux_hypervisor::GuestControlRequest::Status => {
                    rux_hypervisor::GuestControlResponse::Status {
                        record: record.clone(),
                    }
                }
                rux_hypervisor::GuestControlRequest::Exec {
                    command,
                    timeout_seconds,
                } => match console.execute(&command, Duration::from_secs(timeout_seconds)) {
                    Ok(output) => rux_hypervisor::GuestControlResponse::ExecResult {
                        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                        exit_code: output.exit_code,
                    },
                    Err(error) => rux_hypervisor::GuestControlResponse::Error {
                        message: error.to_string(),
                    },
                },
                rux_hypervisor::GuestControlRequest::Stop { .. } => {
                    let started = std::time::Instant::now();
                    let _ = console.request_graceful_poweroff();
                    *requested_graceful = true;
                    let resp = rux_hypervisor::GuestControlResponse::Stopped {
                        shutdown_mode: rux_hypervisor::ShutdownMode::GuestGraceful,
                        elapsed_ms: u64::try_from(started.elapsed().as_millis())
                            .unwrap_or(u64::MAX),
                    };
                    let _ = writeln!(writer, "{}", serde_json::to_string(&resp)?);
                    let _ = writer.flush();
                    return Ok(());
                }
            };
            let _ = writeln!(writer, "{}", serde_json::to_string(&response)?);
            let _ = writer.flush();
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (pipe_path, record, console, requested_graceful);
        anyhow::bail!("persistent HCS guest control requires Windows")
    }
}

fn send_guest_control(
    pipe_path: &std::path::Path,
    request: &rux_hypervisor::GuestControlRequest,
) -> anyhow::Result<rux_hypervisor::GuestControlResponse> {
    #[cfg(windows)]
    {
        use std::io::{BufRead, BufReader};
        let mut pipe = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(pipe_path)?;
        writeln!(pipe, "{}", serde_json::to_string(request)?)?;
        pipe.flush()?;
        let mut reader = BufReader::new(pipe);
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let response: rux_hypervisor::GuestControlResponse = serde_json::from_str(&line)?;
        Ok(response)
    }
    #[cfg(not(windows))]
    {
        let _ = (pipe_path, request);
        anyhow::bail!("persistent HCS guest control requires Windows")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restart_options_preserve_attached_data_disk_configuration() {
        let record = rux_hypervisor::GuestRecord {
            name: "ubuntu-dev".to_owned(),
            pid: 42,
            control_pipe: rux_hypervisor::control_pipe_path("ubuntu-dev"),
            kernel_path: std::path::PathBuf::from("vmlinuz"),
            initrd_path: std::path::PathBuf::from("initrd.cpio.gz"),
            data_disk_path: Some(std::path::PathBuf::from("rootfs.vhdx")),
            cpus: 1,
            memory_mb: 512,
            state: rux_hypervisor::VmState::Running,
            started_at_epoch_s: 1,
            shutdown_mode: None,
            idle_shutdown_seconds: 300,
        };

        let options = restart_options(record, 20);
        assert_eq!(
            options.data_disk,
            Some(std::path::PathBuf::from("rootfs.vhdx"))
        );
        assert_eq!(options.kernel, std::path::PathBuf::from("vmlinuz"));
        assert_eq!(options.initrd, std::path::PathBuf::from("initrd.cpio.gz"));
        assert_eq!(options.shutdown_timeout_seconds, 20);
    }
}
