//! Solix Command-Line Toolchain library interface.

#![forbid(unsafe_code)]

pub mod assets;
pub mod cache;
pub mod cli;
pub mod commands;
pub mod diagnostics;
pub mod github;
pub mod logging;
pub mod process;
pub mod registry;
pub mod solver;
pub mod telemetry;

pub use cli::{
    AddArgs, BuildArgs, CheckArgs, CleanArgs, Cli, Commands, CompileArgs, CompilePackageArgs,
    CompileSourceArgs, CompileSubcommand, DapArgs, DocArgs, ExportArgs, ExportBinariesArgs,
    ExportPackageArgs, ExportSubcommand, FmtArgs, InfoArgs, InitArgs, InstallArgs,
    InstallBinariesArgs, InstallPackageArgs, InstallSubcommand, ListArgs, LspArgs, NewArgs,
    NewNativeArgs, NewPackageArgs, NewSubcommand, RunArgs, RunPackageArgs, RunSourceArgs,
    RunSubcommand, TestArgs, UninstallArgs, UninstallBinariesArgs, UninstallPackageArgs,
    UninstallSubcommand, UpdateArgs, WikiArgs,
};
pub use commands::{
    APPLE_DARWIN_CROSS_IMAGE, CargoBuildStrategy, cross_image_for_triple,
    dockcross_image_for_triple, execute_add, execute_build, execute_check, execute_clean,
    execute_compile, execute_compile_package, execute_compile_source, execute_dap, execute_doc,
    execute_export, execute_fmt, execute_info, execute_init, execute_install,
    execute_install_binaries, execute_install_package, execute_list, execute_lsp, execute_new,
    execute_new_native, execute_new_package, execute_run, execute_run_package, execute_run_source,
    execute_test, execute_uninstall, execute_uninstall_binaries, execute_uninstall_package,
    execute_update, execute_wiki, install_package_artifact, osxcross_cargo_env_vars,
    prepare_effective_cross_config, resolve_bin_store_dir, resolve_cargo_target_cache_dir,
    resolve_cmake_target_cache_dir, resolve_native_triples_for_test, select_cargo_strategy,
    verify_docker_daemon_active, write_zig_toolchain_file_for_test,
};
pub use diagnostics::{render_diagnostics, render_warnings};
pub use logging::{
    SolixLogSubscriber, flush_console_report, install_global_logger, resolve_log_config,
    section_header, stdout_section_header, with_log_sink,
};
pub use process::{
    create_process_command, find_executable_in_path, find_executable_in_search_paths,
};
pub use solver::{
    ClientModuleSolver, InstalledPackageResolver, ManifestPackageResolver,
    resolve_native_cache_dir, resolve_package_store_dir,
};
pub use telemetry::{
    CompileMetricsReport, ProcessTelemetry, RunMetricsReport, capture_process_telemetry,
};

/// Default Git tag stamped into CMake `FetchContent` templates for `solix::ffi`.
///
/// Resolves to `dev` on development builds and `v<CARGO_PKG_VERSION>` on official
/// release builds (`SOLIX_RELEASE_CHANNEL=release`).
pub const DEFAULT_FFI_GIT_TAG: &str = env!("SOLIX_FFI_GIT_TAG");

/// Main programmatic entry point for dispatching CLI commands.
///
/// # Errors
/// Returns an error if any subcommand execution fails.
pub fn run(cli: Cli) -> anyhow::Result<i32> {
    match cli.command {
        Commands::New(args) => {
            execute_new(args)?;
            Ok(0)
        }
        Commands::Compile(args) => {
            execute_compile(args)?;
            Ok(0)
        }
        Commands::Build(args) => {
            execute_build(args)?;
            Ok(0)
        }
        Commands::Run(args) => {
            let code = execute_run(args)?;
            Ok(code)
        }
        Commands::Info(args) => {
            execute_info(args)?;
            Ok(0)
        }
        Commands::Install(args) => {
            execute_install(args)?;
            Ok(0)
        }
        Commands::Export(args) => {
            execute_export(args)?;
            Ok(0)
        }
        Commands::Uninstall(args) => {
            execute_uninstall(args)?;
            Ok(0)
        }
        Commands::List(args) => {
            execute_list(args)?;
            Ok(0)
        }
        Commands::Lsp(args) => {
            execute_lsp(args)?;
            Ok(0)
        }
        Commands::Dap(args) => {
            execute_dap(args)?;
            Ok(0)
        }
        Commands::Fmt(args) => {
            let code = execute_fmt(args)?;
            Ok(code)
        }
        Commands::Doc(args) => {
            execute_doc(args)?;
            Ok(0)
        }
        Commands::Wiki(args) => {
            execute_wiki(args)?;
            Ok(0)
        }
        Commands::Clean(args) => {
            execute_clean(args)?;
            Ok(0)
        }
        Commands::Check(args) => execute_check(args),
        Commands::Test(args) => execute_test(args),
        Commands::Init(args) => {
            execute_init(args)?;
            Ok(0)
        }
        Commands::Add(args) => {
            execute_add(args)?;
            Ok(0)
        }
        Commands::Update(args) => {
            execute_update(args)?;
            Ok(0)
        }
    }
}
