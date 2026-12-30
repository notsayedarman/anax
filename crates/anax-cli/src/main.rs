//! Anax CLI: the primary interface to the runtime.
//!
//! Stateless engine operations run in-process against the library crates.
//! Stateful operations (memory branches, environment sessions, VRAM
//! residency) go to the engine daemon over its local Unix socket.

mod commands;
mod complete;
mod config;
mod doctor;
mod engine;
mod mcp;
mod platform;
mod procstat;

use anax_core::json::Json;
use clap::{Args, Parser, Subcommand};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

static QUIET: AtomicBool = AtomicBool::new(false);

pub fn is_quiet() -> bool {
    QUIET.load(Ordering::Relaxed)
}

#[derive(Parser, Debug)]
#[command(
    name = "anax",
    version,
    about = "Anax: a local, memory-centric AI runtime",
    long_about = "Anax keeps learned methods, identity and evidence in a versioned Mind Image and runs small local models as organs.\n\nThe CLI is the primary interface. Stateless commands run in-process; branch, environment-session and VRAM commands use the local engine daemon (`anax engine`)."
)]
struct Cli {
    /// Emit JSON where the command supports it.
    #[arg(long, global = true)]
    json: bool,
    /// Suppress informational messages.
    #[arg(long, global = true)]
    quiet: bool,
    /// Verbose tracing output.
    #[arg(long, global = true)]
    verbose: bool,
    #[command(subcommand)]
    command: Command,
}

/// Arguments for a wrapped engine command: parsed by the command itself.
#[derive(Args, Debug)]
struct Legacy {
    #[arg(
        trailing_var_arg = true,
        allow_hyphen_values = true,
        value_name = "ARGS",
        help = "Arguments for this command; see its own usage text"
    )]
    args: Vec<String>,
}

#[derive(Args, Debug, Clone)]
struct EngineFlags {
    /// Workspace root the engine is bounded to.
    #[arg(long)]
    workspace: Option<PathBuf>,
    /// Engine control socket.
    #[arg(long)]
    socket: Option<PathBuf>,
    /// VRAM budget in MiB.
    #[arg(long)]
    vram_mib: Option<u32>,
    /// VRAM kept free for activations.
    #[arg(long)]
    reserve_mib: Option<u32>,
    /// TCP listen address for cross-machine sync (e.g. "127.0.0.1:0").
    /// When set, the daemon also binds a TCP listener serving the same
    /// line protocol as the Unix socket (idea #20).
    #[arg(long)]
    tcp_listen: Option<String>,
    /// Start the engine first if it is not running (runtime commands).
    #[arg(long)]
    start: bool,
}

#[derive(Args, Debug)]
struct InitArgs {
    /// Workspace root to record in the config.
    #[arg(long)]
    workspace: Option<PathBuf>,
    /// Overwrite an existing config file.
    #[arg(long)]
    force: bool,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Create the config and state directories with their default config.
    Init(InitArgs),
    /// Guided installation: hardware screen, model choice, configuration.
    Install(Legacy),
    /// Guided setup of external pieces (the API endpoint).
    Setup {
        #[command(subcommand)]
        cmd: SetupCmd,
    },
    /// Start the engine daemon (alias of `engine start`).
    Start(EngineFlags),
    /// Stop the engine daemon (alias of `engine stop`).
    Stop(EngineFlags),
    /// Restart the engine daemon.
    Restart(EngineFlags),
    /// Show engine status.
    Status(EngineFlags),
    /// Readiness report: OS, CPU, RAM, GPU, models, runner.
    Doctor,
    /// VRAM admission against the budget (same flags as before).
    Budget(Legacy),
    /// Inspect and change the persisted configuration.
    Config {
        #[command(subcommand)]
        cmd: ConfigCmd,
    },
    /// Engine process control and the daemon itself.
    Engine {
        #[command(subcommand)]
        cmd: EngineCmd,
    },
    /// Stateful runtime operations, executed by the engine daemon.
    Runtime {
        #[command(flatten)]
        flags: EngineFlags,
        #[command(subcommand)]
        cmd: RuntimeCmd,
    },
    /// Agent planning and tool discovery.
    Agent {
        #[command(subcommand)]
        cmd: AgentCmd,
    },
    /// Organ models.
    Model {
        #[command(subcommand)]
        cmd: ModelCmd,
    },
    /// Mind Image operations.
    Image {
        #[command(subcommand)]
        cmd: ImageCmd,
    },
    /// Assimilate a CSV of numeric rows into verified methods.
    Assimilate(Legacy),
    /// Assimilate TSV text pairs into a verified text method.
    AssimilateText(Legacy),
    /// Apply the verified text method to one input.
    ApplyText(Legacy),
    /// Answer a numeric query from verified methods.
    Ask(Legacy),
    /// Render verified methods as an SVG sheet.
    Draw(Legacy),
    /// Compare flat, arity-filtered and indexed lookup.
    Ablate(Legacy),
    /// The same ablation over a real image.
    AblateImage(Legacy),
    /// Run one pooled sense (text, vision, hearing, speech).
    Sense(Legacy),
    /// Ask the organ model for a gated tool plan.
    Plan(Legacy),
    /// Inspect a GGUF file.
    Gguf(Legacy),
    /// Run the frozen JEPA encoder.
    Jepa(Legacy),
    /// Measure wall time, peak RSS and VRAM of a command tree.
    Measure(Legacy),
    /// Random-policy baseline on a MiniGrid environment.
    Env(Legacy),
    /// Discovery loop over a world model.
    Discover(Legacy),
    /// Compare exact, NN and hybrid world models.
    Methods(Legacy),
    /// Q-learning / linear Q / REINFORCE / R-max on MiniGrid.
    Learn(Legacy),
    /// Options learner.
    LearnOptions(Legacy),
    /// Multi-task metacognitive controller.
    LearnMulti(Legacy),
    /// Map-based navigation policy.
    Map(Legacy),
    /// Persist or resume the spatial map in a Mind Image.
    MapImage(Legacy),
    /// Feed a dataset into the Mind Image in batches.
    Feed(Legacy),
    /// Learn from feedback rows: re-induce, verify, retire the old method.
    Experience(Legacy),
    /// Score sources for consilience and optionally draw an SVG card.
    Consilience(Legacy),
    /// Durable notes across agent sessions: remember, recall.
    Memory(Legacy),
    /// Follow the engine's event stream (JSON lines).
    Events(EngineFlags),
    /// Tail the engine log.
    Logs {
        /// Follow the log as it grows.
        #[arg(long)]
        follow: bool,
        /// Number of trailing lines to show first.
        #[arg(long)]
        lines: Option<usize>,
    },
    /// Combined environment, engine and configuration report.
    Diagnostics,
    /// Interactive shell: each line runs as its own `anax` command.
    Shell,
    /// Terminal dashboard over the engine (q quits, tab switches views).
    Tui(EngineFlags),
    /// Print a shell completion script (bash, zsh, fish, powershell, elvish).
    Completions { shell: clap_complete::Shell },
}

#[derive(Subcommand, Debug)]
enum SetupCmd {
    /// Bind an OpenAI-compatible endpoint to the organ roles.
    Api {
        #[arg(long)]
        base_url: Option<String>,
        #[arg(long)]
        model: Option<String>,
        /// Environment variable holding the key (never the key itself).
        #[arg(long)]
        key_env: Option<String>,
        /// No prompts; fail if the endpoint does not answer.
        #[arg(long)]
        yes: bool,
        /// Probe and print, but do not save.
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Subcommand, Debug)]
enum ConfigCmd {
    /// Print the effective configuration.
    Show,
    /// Read one key.
    Get { key: String },
    /// Set one key and save the config.
    Set { key: String, value: String },
    /// Print the config file path.
    Path,
}

#[derive(Subcommand, Debug)]
enum EngineCmd {
    /// Start the daemon in the background.
    Start(EngineFlags),
    /// Stop the daemon.
    Stop(EngineFlags),
    /// Restart the daemon.
    Restart(EngineFlags),
    /// Show daemon status.
    Status(EngineFlags),
    /// Query the running daemon's health endpoint.
    Health(EngineFlags),
    /// Run the daemon in the foreground.
    Run(EngineFlags),
}

#[derive(Subcommand, Debug)]
enum RuntimeCmd {
    /// Send a raw request to the engine.
    Call {
        #[arg(long, default_value = "GET")]
        method: String,
        #[arg(long)]
        path: String,
        /// JSON request body.
        #[arg(long)]
        body: Option<String>,
    },
    /// Mind Image lifecycle inside the engine.
    Image {
        #[command(subcommand)]
        cmd: RuntimeImageCmd,
    },
    /// Method operations inside the engine.
    Method {
        #[command(subcommand)]
        cmd: RuntimeMethodCmd,
    },
    /// Run one pooled sense in the engine.
    Sense {
        /// text | vision | hearing | speech
        kind: String,
        /// The prompt, image path or audio path, depending on the kind.
        input: String,
        #[arg(long)]
        output: Option<String>,
    },
    /// Memory branches.
    Branch {
        #[command(subcommand)]
        cmd: BranchCmd,
    },
    /// VRAM residency.
    Resource {
        #[command(subcommand)]
        cmd: ResourceCmd,
    },
    /// Environment session.
    Env {
        #[command(subcommand)]
        cmd: EnvCmd,
    },
    /// In-process KV context (the engine must be built with the `kv` feature).
    Kv {
        #[command(subcommand)]
        cmd: KvCmd,
    },
    /// Fast-forward sync from a peer daemon (distributed Mind Image).
    Sync {
        /// Peer daemon socket path (omit when --tcp is given).
        socket: Option<String>,
        /// Peer TCP loopback endpoint (host:port) instead of a socket.
        #[arg(long)]
        tcp: Option<String>,
    },
    /// Save, load or resume the spatial map in an image.
    MapImage {
        /// save | load | resume
        #[arg(long, default_value = "save")]
        op: String,
        #[arg(long)]
        image: Option<String>,
        #[arg(long)]
        compartment: Option<String>,
        #[arg(long)]
        max_steps: Option<u32>,
    },
}

#[derive(Subcommand, Debug)]
enum RuntimeImageCmd {
    /// Create a new image at a workspace-relative path.
    Create { path: String },
    /// Open an existing image.
    Open { path: String },
    /// Save the active image durably.
    Save,
    /// Reload and compare identity and routing.
    Verify,
    /// Show the active image: identity, facets, ledger, claims.
    Show,
    /// Verified methods in the active image.
    Methods,
    /// Ledger records of the active image.
    Ledger,
    /// Runtime state summary.
    State,
}

#[derive(Subcommand, Debug)]
enum RuntimeMethodCmd {
    /// Induce and verify numeric methods from a CSV dataset.
    Assimilate {
        dataset: String,
        #[arg(long)]
        max_nodes: Option<u32>,
        #[arg(long)]
        min_held_out: Option<f64>,
    },
    /// Induce and verify a text method from a TSV dataset.
    AssimilateText {
        dataset: String,
        #[arg(long)]
        max_ops: Option<u32>,
    },
    /// Answer a numeric query from verified methods.
    Ask {
        /// Comma-separated numbers, e.g. 3,9
        inputs: String,
    },
    /// Multi-daemon debate: ask every --socket daemon and majority-vote.
    Debate {
        /// Daemon socket paths (repeatable). Default: the configured engine socket.
        #[arg(long = "socket")]
        sockets: Vec<std::path::PathBuf>,
        /// Comma-separated numbers, e.g. 3,9
        inputs: String,
    },
    /// Apply the verified text method.
    ApplyText { input: String },
    /// Compare flat, arity-filtered and indexed lookup.
    Ablate {
        #[arg(long, default_value = "image")]
        mode: String,
        #[arg(long)]
        methods: Option<u32>,
        #[arg(long)]
        queries: Option<u32>,
        #[arg(long)]
        repeats: Option<u32>,
        #[arg(long)]
        arities: Option<u32>,
    },
    /// Render verified methods as an SVG sheet.
    Draw { out: String },
}

#[derive(Subcommand, Debug)]
enum KvCmd {
    /// Load a GGUF model and open the KV context in the engine.
    Open {
        model: String,
        #[arg(long)]
        n_ctx: Option<u32>,
        #[arg(long)]
        n_batch: Option<u32>,
        #[arg(long)]
        n_seq_max: Option<u32>,
        #[arg(long)]
        threads: Option<u32>,
    },
    /// Fork a branch from another (default parent: main).
    Fork {
        name: String,
        #[arg(long)]
        parent: Option<String>,
    },
    /// Decode one token at a position on a branch.
    Decode { name: String, token: u32, pos: u32 },
    /// Save the branch's rollback point.
    Snapshot { name: String },
    /// Restore the branch's snapshot.
    Rollback { name: String },
    /// Drop a branch (the root cannot be evicted).
    Evict { name: String },
    /// Release the context and its accounting.
    Close,
    /// Show branches, sizes and residency.
    Show,
}

#[derive(Subcommand, Debug)]
enum BranchCmd {
    /// List branches and the active one.
    List,
    /// Fork a branch, optionally from a parent.
    Fork {
        id: String,
        #[arg(long)]
        parent: Option<String>,
    },
    /// Mark a branch read-only.
    Snapshot { id: String },
    /// Restore a branch's fork-time overlay.
    Rollback { id: String },
    /// Remove a branch that has no children.
    Evict { id: String },
    /// Make a branch the active view.
    Switch { id: String },
}

#[derive(Subcommand, Debug)]
enum ResourceCmd {
    /// Show objects and VRAM usage.
    Show,
    /// Admit an object into VRAM.
    Admit { name: String, mib: u32 },
    /// Release a resident object.
    Release { name: String },
}

#[derive(Subcommand, Debug)]
enum EnvCmd {
    /// Open an environment session.
    Open {
        #[arg(long, default_value = "MiniGrid-Empty-5x5-v0")]
        env_id: String,
        #[arg(long)]
        map_size: Option<u32>,
        #[arg(long)]
        seed: Option<u64>,
    },
    /// Step the environment (MiniGrid action 0-6).
    Step { action: u32 },
    /// Close the environment session.
    Close,
}

#[derive(Subcommand, Debug)]
enum AgentCmd {
    /// List the planner's tools and their reversibility classes.
    Tools,
    /// Ask the organ model for a plan and run it through the gate.
    Plan(Legacy),
    /// Chat with the agent: one turn with TEXT, or interactive without it.
    Chat(Legacy),
    /// List, show, fork or delete agent sessions.
    Sessions(Legacy),
}

#[derive(Subcommand, Debug)]
enum ModelCmd {
    /// List GGUF models in the model directory.
    List {
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Parse a GGUF file and print metadata and tensors.
    Inspect { path: String },
    /// Parse a GGUF file and exit nonzero on failure.
    Test { path: String },
    /// Run the frozen JEPA encoder on a pseudo-image.
    Jepa(Legacy),
    /// Search Hugging Face for GGUF repositories.
    Search { query: String },
    /// Download a GGUF file from a Hugging Face repository.
    Pull {
        repo: String,
        /// File inside the repository (default: the only GGUF, else required).
        #[arg(long)]
        file: Option<String>,
        /// Destination directory (default: the configured model directory).
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Print the resolved URL and destination only.
        #[arg(long)]
        dry_run: bool,
    },
    /// Recommend catalog models for this machine's hardware.
    Recommend,
}

#[derive(Subcommand, Debug)]
enum ImageCmd {
    /// Create a new Mind Image.
    Init { path: String },
    /// Inspect an image.
    Show {
        path: String,
        /// Print facet and ledger text too.
        #[arg(long)]
        text: bool,
    },
    /// Reload and compare identity and routing.
    Verify {
        path: String,
        /// Trusted public key as hex or a file (default: config trusted_pubkey).
        #[arg(long)]
        pubkey: Option<String>,
    },
    /// Generate an Ed25519 key pair (mind.key, mind.pub).
    Keygen {
        /// Directory for the keys (default: `<config>`/keys).
        #[arg(long)]
        out: Option<PathBuf>,
        /// Replace an existing key.
        #[arg(long)]
        force: bool,
    },
    /// Sign an image with an Ed25519 key.
    Sign {
        path: String,
        /// Secret key file (default: `<config>`/keys/mind.key).
        #[arg(long)]
        key: Option<PathBuf>,
    },
}

fn engine_flags(flags: &EngineFlags) -> anyhow::Result<engine::state::EngineConfig> {
    commands::engine::resolve(
        flags.workspace.clone(),
        flags.socket.clone(),
        flags.vram_mib,
        flags.reserve_mib,
        flags.tcp_listen.clone(),
    )
}

fn socket_only(flags: &EngineFlags) -> engine::state::EngineConfig {
    let mut engine = config::Config::load().engine();
    if let Some(socket) = &flags.socket {
        engine.socket = socket.clone();
    }
    engine
}

fn main() -> anyhow::Result<()> {
    // Keep Rust's ignored SIGPIPE (writes to a dead child return an error
    // instead of killing the process), but a closed stdout (`anax ... | head`)
    // should end quietly like a Unix tool, not with a panic backtrace.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let text = info
            .payload()
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| info.payload().downcast_ref::<&str>().copied())
            .unwrap_or("");
        if text.contains("Broken pipe") || text.contains("broken pipe") {
            std::process::exit(141);
        }
        default_hook(info);
    }));
    run(Cli::parse())
}

fn run(cli: Cli) -> anyhow::Result<()> {
    if cli.quiet {
        QUIET.store(true, Ordering::Relaxed);
    }
    if cli.verbose {
        use tracing_subscriber::EnvFilter;
        let filter =
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("anax=debug"));
        let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
    }
    let (json, quiet, verbose) = (cli.json, cli.quiet, cli.verbose);

    match cli.command {
        Command::Init(args) => init(args),
        Command::Install(args) => commands::install::install(&args.args),
        Command::Setup { cmd } => match cmd {
            SetupCmd::Api {
                base_url,
                model,
                key_env,
                yes,
                dry_run,
            } => {
                let mut args: Vec<String> = Vec::new();
                if let Some(v) = base_url {
                    args.push("--base-url".into());
                    args.push(v);
                }
                if let Some(v) = model {
                    args.push("--model".into());
                    args.push(v);
                }
                if let Some(v) = key_env {
                    args.push("--key-env".into());
                    args.push(v);
                }
                if yes {
                    args.push("--yes".into());
                }
                if dry_run {
                    args.push("--dry-run".into());
                }
                commands::setup::api(&args)
            }
        },
        Command::Start(flags) => commands::engine::start(engine_flags(&flags)?),
        Command::Stop(flags) => commands::engine::stop(&socket_only(&flags)),
        Command::Restart(flags) => commands::engine::restart(engine_flags(&flags)?),
        Command::Status(flags) => commands::engine::status(&engine_flags(&flags)?, json),
        Command::Doctor => {
            doctor::doctor();
            Ok(())
        }
        Command::Budget(args) => {
            doctor::budget(&args.args);
            Ok(())
        }
        Command::Config { cmd } => config_cmd(cmd, json),
        Command::Engine { cmd } => match cmd {
            EngineCmd::Start(flags) => commands::engine::start(engine_flags(&flags)?),
            EngineCmd::Stop(flags) => commands::engine::stop(&socket_only(&flags)),
            EngineCmd::Restart(flags) => commands::engine::restart(engine_flags(&flags)?),
            EngineCmd::Status(flags) => commands::engine::status(&engine_flags(&flags)?, json),
            EngineCmd::Health(flags) => commands::engine::health(&engine_flags(&flags)?, json),
            EngineCmd::Run(flags) => commands::engine::run(engine_flags(&flags)?),
        },
        Command::Runtime { flags, cmd } => runtime_cmd(&flags, cmd),
        Command::Agent { cmd } => match cmd {
            AgentCmd::Tools => {
                agent_tools();
                Ok(())
            }
            AgentCmd::Plan(args) => {
                commands::plan::plan_cmd(&args.args);
                Ok(())
            }
            AgentCmd::Chat(args) => commands::agent::chat(&args.args),
            AgentCmd::Sessions(args) => commands::agent::sessions(&args.args),
        },
        Command::Model { cmd } => match cmd {
            ModelCmd::List { dir } => {
                let dir = dir.unwrap_or_else(|| config::Config::load().model_dir);
                commands::model::list_models(&dir, json);
                Ok(())
            }
            ModelCmd::Inspect { path } => {
                commands::model::inspect(&path, json);
                Ok(())
            }
            ModelCmd::Test { path } => {
                commands::model::test_model(&path);
                Ok(())
            }
            ModelCmd::Jepa(args) => {
                commands::model::jepa_cmd(&args.args);
                Ok(())
            }
            ModelCmd::Search { query } => commands::models::search(&query, json),
            ModelCmd::Pull {
                repo,
                file,
                dir,
                dry_run,
            } => {
                let dir = dir.unwrap_or_else(|| config::Config::load().model_dir);
                commands::models::pull(&repo, file.as_deref(), &dir, dry_run)
                    .map_err(anyhow::Error::msg)?;
                Ok(())
            }
            ModelCmd::Recommend => commands::models::recommend_cmd(json),
        },
        Command::Image { cmd } => {
            let mut args: Vec<String> = Vec::new();
            match cmd {
                ImageCmd::Init { path } => {
                    args.push("init".into());
                    args.push(path);
                }
                ImageCmd::Show { path, text } => {
                    args.push("show".into());
                    args.push(path);
                    if text {
                        args.push("--text".into());
                    }
                }
                ImageCmd::Verify { path, pubkey } => {
                    args.push("verify".into());
                    args.push(path);
                    if let Some(key) = pubkey {
                        args.push("--pubkey".into());
                        args.push(key);
                    }
                }
                ImageCmd::Keygen { out, force } => {
                    commands::image::keygen(out.as_deref(), force);
                    return Ok(());
                }
                ImageCmd::Sign { path, key } => {
                    commands::image::sign_cmd(&path, key.as_deref());
                    return Ok(());
                }
            }
            commands::image::image(&args);
            Ok(())
        }
        Command::Assimilate(args) => {
            commands::image::assimilate_cmd(&args.args);
            Ok(())
        }
        Command::AssimilateText(args) => {
            commands::image::assimilate_text_cmd(&args.args);
            Ok(())
        }
        Command::ApplyText(args) => {
            commands::image::apply_text_cmd(&args.args);
            Ok(())
        }
        Command::Ask(args) => {
            commands::image::ask(&args.args);
            Ok(())
        }
        Command::Draw(args) => {
            commands::image::draw_cmd(&args.args);
            Ok(())
        }
        Command::Ablate(args) => {
            commands::image::ablate(&args.args);
            Ok(())
        }
        Command::AblateImage(args) => {
            commands::image::ablate_image_cmd(&args.args);
            Ok(())
        }
        Command::Sense(args) => {
            commands::sense::sense_cmd(&args.args);
            Ok(())
        }
        Command::Plan(args) => {
            commands::plan::plan_cmd(&args.args);
            Ok(())
        }
        Command::Gguf(args) => {
            commands::model::gguf_cmd(&args.args);
            Ok(())
        }
        Command::Jepa(args) => {
            commands::model::jepa_cmd(&args.args);
            Ok(())
        }
        Command::Measure(args) => {
            commands::model::measure_cmd(&args.args);
            Ok(())
        }
        Command::Env(args) => {
            commands::env::env_cmd(&args.args);
            Ok(())
        }
        Command::Discover(args) => {
            commands::env::discover_cmd(&args.args);
            Ok(())
        }
        Command::Methods(args) => {
            commands::env::methods_cmd(&args.args);
            Ok(())
        }
        Command::Learn(args) => {
            commands::env::learn_cmd(&args.args);
            Ok(())
        }
        Command::LearnOptions(args) => {
            commands::env::learn_options_cmd(&args.args);
            Ok(())
        }
        Command::LearnMulti(args) => {
            commands::env::learn_multi_cmd(&args.args);
            Ok(())
        }
        Command::Map(args) => {
            commands::map::map_cmd(&args.args);
            Ok(())
        }
        Command::MapImage(args) => {
            commands::map::map_image_cmd(&args.args);
            Ok(())
        }
        Command::Feed(args) => {
            commands::feed::feed_cmd(&args.args);
            Ok(())
        }
        Command::Experience(args) => {
            commands::image::experience_cmd(&args.args);
            Ok(())
        }
        Command::Consilience(args) => commands::consilience::consilience(&args.args, json),
        Command::Memory(args) => {
            commands::memory::memory_cmd(&args.args);
            Ok(())
        }
        Command::Events(flags) => commands::engine::events(&socket_only(&flags)),
        Command::Logs { follow, lines } => commands::engine::logs(follow, lines),
        Command::Diagnostics => diagnostics(json),
        Command::Shell => shell(json, quiet, verbose),
        Command::Tui(flags) => {
            let engine = engine_flags(&flags)?;
            if flags.start {
                commands::engine::start(engine.clone())?;
            }
            commands::tui::run(engine)
        }
        Command::Completions { shell } => commands::completions::run(shell),
    }
}

fn init(args: InitArgs) -> anyhow::Result<()> {
    let mut cfg = config::Config::load();
    if let Some(workspace) = args.workspace {
        cfg.workspace = config::expand(&workspace.to_string_lossy());
        cfg.model_dir = cfg.workspace.join("models");
    }
    let path = config::config_path();
    let overwrite = if path.exists() && !args.force {
        if std::io::IsTerminal::is_terminal(&std::io::stdin()) {
            dialoguer::Confirm::new()
                .with_prompt(format!("{} exists; overwrite?", path.display()))
                .default(false)
                .interact()?
        } else {
            false
        }
    } else {
        true
    };
    if overwrite {
        std::fs::create_dir_all(&cfg.workspace)?;
        cfg.save()?;
    } else if !is_quiet() {
        println!(
            "config exists: {} (use --force to overwrite)",
            path.display()
        );
    }
    std::fs::create_dir_all(config::state_dir())?;
    if !is_quiet() {
        println!("config    {}", path.display());
        println!("state     {}", config::state_dir().display());
        println!("log       {}", config::log_path().display());
        println!("socket    {}", cfg.socket.display());
        println!("workspace {}", cfg.workspace.display());
    }
    Ok(())
}

fn config_cmd(cmd: ConfigCmd, json: bool) -> anyhow::Result<()> {
    match cmd {
        ConfigCmd::Show => {
            let cfg = config::Config::load();
            if json {
                println!("{}", cfg.to_json());
            } else {
                for key in config::Config::keys() {
                    println!("{key:<11} {}", cfg.get(key).unwrap_or_default());
                }
            }
        }
        ConfigCmd::Get { key } => {
            let cfg = config::Config::load();
            match cfg.get(&key) {
                Some(value) => println!("{value}"),
                None => anyhow::bail!(
                    "unknown key {key}; known: {}",
                    config::Config::keys().join(", ")
                ),
            }
        }
        ConfigCmd::Set { key, value } => {
            let mut cfg = config::Config::load();
            cfg.set(&key, &value).map_err(anyhow::Error::msg)?;
            cfg.save()?;
            if json {
                println!("{}", cfg.to_json());
            } else if !is_quiet() {
                println!("{key} = {}", cfg.get(&key).unwrap_or_default());
            }
        }
        ConfigCmd::Path => println!("{}", config::config_path().display()),
    }
    Ok(())
}

fn runtime_cmd(flags: &EngineFlags, cmd: RuntimeCmd) -> anyhow::Result<()> {
    let engine = engine_flags(flags)?;
    if flags.start {
        commands::engine::start(engine.clone())?;
    }
    match cmd {
        RuntimeCmd::Call { method, path, body } => {
            commands::runtime::call(&engine, &method, &path, body.as_deref())
        }
        RuntimeCmd::Image { cmd } => match cmd {
            RuntimeImageCmd::Create { path } => commands::runtime::post(
                &engine,
                "/api/image/create",
                j_obj(vec![("path", Json::Str(path))]),
            ),
            RuntimeImageCmd::Open { path } => commands::runtime::post(
                &engine,
                "/api/image/open",
                j_obj(vec![("path", Json::Str(path))]),
            ),
            RuntimeImageCmd::Save => {
                commands::runtime::post(&engine, "/api/image/save", Json::Null)
            }
            RuntimeImageCmd::Verify => {
                commands::runtime::post(&engine, "/api/image/verify", Json::Null)
            }
            RuntimeImageCmd::Show => commands::runtime::get(&engine, "/api/image"),
            RuntimeImageCmd::Methods => commands::runtime::get(&engine, "/api/methods"),
            RuntimeImageCmd::Ledger => commands::runtime::get(&engine, "/api/ledger"),
            RuntimeImageCmd::State => commands::runtime::get(&engine, "/api/state"),
        },
        RuntimeCmd::Method { cmd } => match cmd {
            RuntimeMethodCmd::Assimilate {
                dataset,
                max_nodes,
                min_held_out,
            } => {
                let mut pairs = vec![("dataset", Json::Str(dataset))];
                if let Some(n) = max_nodes {
                    pairs.push(("maxNodes", j_num(n as f64)));
                }
                if let Some(t) = min_held_out {
                    pairs.push(("minHeldOut", j_num(t)));
                }
                commands::runtime::post(&engine, "/api/assimilate", j_obj(pairs))
            }
            RuntimeMethodCmd::AssimilateText { dataset, max_ops } => {
                let mut pairs = vec![("dataset", Json::Str(dataset))];
                if let Some(n) = max_ops {
                    pairs.push(("maxOps", j_num(n as f64)));
                }
                commands::runtime::post(&engine, "/api/assimilate-text", j_obj(pairs))
            }
            RuntimeMethodCmd::Ask { inputs } => {
                let values: Result<Vec<f64>, _> = inputs
                    .split(',')
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| s.trim().parse::<f64>())
                    .collect();
                let values = values
                    .map_err(|_| anyhow::anyhow!("inputs must be comma-separated numbers"))?;
                commands::runtime::post(
                    &engine,
                    "/api/ask",
                    j_obj(vec![(
                        "inputs",
                        Json::Arr(values.into_iter().map(j_num).collect()),
                    )]),
                )
            }
            RuntimeMethodCmd::Debate { sockets, inputs } => {
                let values: Result<Vec<f64>, _> = inputs
                    .split(',')
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| s.trim().parse::<f64>())
                    .collect();
                let values = values
                    .map_err(|_| anyhow::anyhow!("inputs must be comma-separated numbers"))?;
                let sockets = if sockets.is_empty() {
                    vec![engine.socket.clone()]
                } else {
                    sockets
                };
                commands::runtime::debate(&sockets, &values)
            }
            RuntimeMethodCmd::ApplyText { input } => commands::runtime::post(
                &engine,
                "/api/apply-text",
                j_obj(vec![("input", Json::Str(input))]),
            ),
            RuntimeMethodCmd::Ablate {
                mode,
                methods,
                queries,
                repeats,
                arities,
            } => {
                let mut pairs = vec![("mode", Json::Str(mode))];
                if let Some(v) = methods {
                    pairs.push(("methods", j_num(v as f64)));
                }
                if let Some(v) = queries {
                    pairs.push(("queries", j_num(v as f64)));
                }
                if let Some(v) = repeats {
                    pairs.push(("repeats", j_num(v as f64)));
                }
                if let Some(v) = arities {
                    pairs.push(("arities", j_num(v as f64)));
                }
                commands::runtime::post(&engine, "/api/ablate", j_obj(pairs))
            }
            RuntimeMethodCmd::Draw { out } => {
                commands::runtime::post(&engine, "/api/draw", j_obj(vec![("out", Json::Str(out))]))
            }
        },
        RuntimeCmd::Sense {
            kind,
            input,
            output,
        } => {
            let mut pairs = vec![("kind", Json::Str(kind)), ("input", Json::Str(input))];
            if let Some(out) = output {
                pairs.push(("output", Json::Str(out)));
            }
            commands::runtime::post(&engine, "/api/sense", j_obj(pairs))
        }
        RuntimeCmd::Branch { cmd } => match cmd {
            BranchCmd::List => commands::runtime::branch(&engine, "list", None, None),
            BranchCmd::Fork { id, parent } => {
                commands::runtime::branch(&engine, "fork", Some(id), parent)
            }
            BranchCmd::Snapshot { id } => {
                commands::runtime::branch(&engine, "snapshot", Some(id), None)
            }
            BranchCmd::Rollback { id } => {
                commands::runtime::branch(&engine, "rollback", Some(id), None)
            }
            BranchCmd::Evict { id } => commands::runtime::branch(&engine, "evict", Some(id), None),
            BranchCmd::Switch { id } => {
                commands::runtime::branch(&engine, "switch", Some(id), None)
            }
        },
        RuntimeCmd::Resource { cmd } => match cmd {
            ResourceCmd::Show => commands::runtime::resource(&engine, "show", None, None),
            ResourceCmd::Admit { name, mib } => {
                commands::runtime::resource(&engine, "admit", Some(name), Some(mib))
            }
            ResourceCmd::Release { name } => {
                commands::runtime::resource(&engine, "release", Some(name), None)
            }
        },
        RuntimeCmd::Env { cmd } => match cmd {
            EnvCmd::Open {
                env_id,
                map_size,
                seed,
            } => commands::runtime::env(&engine, "open", Some(env_id), map_size, seed, None),
            EnvCmd::Step { action } => {
                commands::runtime::env(&engine, "step", None, None, None, Some(action))
            }
            EnvCmd::Close => commands::runtime::env(&engine, "close", None, None, None, None),
        },
        RuntimeCmd::MapImage {
            op,
            image,
            compartment,
            max_steps,
        } => commands::runtime::map_image(&engine, &op, image, compartment, max_steps),
        RuntimeCmd::Kv { cmd } => kv_cmd(&engine, cmd),
        RuntimeCmd::Sync { socket, tcp } => {
            let body = match (tcp, socket) {
                (Some(addr), _) => j_obj(vec![("tcp", Json::Str(addr))]),
                (None, Some(path)) => j_obj(vec![("socket", Json::Str(path))]),
                (None, None) => {
                    anyhow::bail!("sync needs a peer socket path or --tcp host:port")
                }
            };
            commands::runtime::post(&engine, "/api/sync/pull", body)
        }
    }
}

fn agent_tools() {
    let mut table = comfy_table::Table::new();
    table.set_header(vec!["tool", "reversibility"]);
    for (name, class) in commands::plan::tools() {
        table.add_row(vec![name, class]);
    }
    println!("{table}");
}

fn diagnostics(json: bool) -> anyhow::Result<()> {
    let readiness = doctor::readiness();
    let cfg = config::Config::load();
    let running = engine::request(&cfg.socket, "GET", "/api/health", &Json::Null).ok();
    if json {
        let body = Json::Obj(
            [
                (
                    "version".to_string(),
                    Json::Str(env!("CARGO_PKG_VERSION").into()),
                ),
                ("os".to_string(), Json::Str(readiness.os.clone())),
                ("cpu".to_string(), Json::Str(readiness.cpu.clone())),
                (
                    "ramGib".to_string(),
                    readiness.ram_gib.map(Json::Num).unwrap_or(Json::Null),
                ),
                (
                    "gpu".to_string(),
                    readiness
                        .gpu
                        .as_ref()
                        .map(|(n, m)| Json::Str(format!("{n} {m} MiB")))
                        .unwrap_or(Json::Null),
                ),
                ("models".to_string(), Json::Num(readiness.models as f64)),
                ("runner".to_string(), Json::Bool(readiness.runner)),
                (
                    "workspace".to_string(),
                    Json::Str(cfg.workspace.display().to_string()),
                ),
                (
                    "socket".to_string(),
                    Json::Str(cfg.socket.display().to_string()),
                ),
                ("engineRunning".to_string(), Json::Bool(running.is_some())),
                (
                    "config".to_string(),
                    Json::Str(config::config_path().display().to_string()),
                ),
                (
                    "log".to_string(),
                    Json::Str(config::log_path().display().to_string()),
                ),
            ]
            .into_iter()
            .collect(),
        );
        println!("{body}");
        return Ok(());
    }
    doctor::doctor();
    println!("  cli      anax {}", env!("CARGO_PKG_VERSION"));
    println!("  config   {}", config::config_path().display());
    println!(
        "  engine   {} at {}",
        if running.is_some() {
            "running"
        } else {
            "stopped"
        },
        cfg.socket.display()
    );
    Ok(())
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn j_obj(pairs: Vec<(&str, Json)>) -> Json {
    Json::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn j_num(n: f64) -> Json {
    Json::Num(n)
}

/// Interactive shell: each line is tokenized and run as its own `anax`
/// process. A command that exits or panics cannot take the shell down, and
/// daemon state persists across lines because the engine owns it.
fn shell(json: bool, quiet: bool, verbose: bool) -> anyhow::Result<()> {
    use std::io::Write as _;
    let exe = std::env::current_exe()?;
    let mut prefix: Vec<&str> = Vec::new();
    if json {
        prefix.push("--json");
    }
    if quiet {
        prefix.push("--quiet");
    }
    if verbose {
        prefix.push("--verbose");
    }
    if !quiet {
        println!("Anax shell. `help` lists commands, `exit` leaves.");
    }
    if std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        return shell_interactive(&exe, &prefix, quiet);
    }
    let stdin = std::io::stdin();
    loop {
        print!("anax> ");
        std::io::stdout().flush()?;
        let mut line = String::new();
        if stdin.read_line(&mut line)? == 0 {
            break;
        }
        if !shell_line(&exe, &prefix, &line)? {
            break;
        }
    }
    Ok(())
}

/// One shell line: run it as its own `anax` process. Returns false to exit.
fn shell_line(exe: &Path, prefix: &[&str], line: &str) -> anyhow::Result<bool> {
    let tokens = shell_tokens(line);
    if tokens.is_empty() {
        return Ok(true);
    }
    if tokens.len() == 1 && matches!(tokens[0].as_str(), "exit" | "quit") {
        return Ok(false);
    }
    if tokens[0] == "shell" {
        eprintln!("already in a shell");
        return Ok(true);
    }
    let status = std::process::Command::new(exe)
        .args(prefix)
        .args(&tokens)
        .status()?;
    if !status.success() {
        eprintln!("[exit {}]", status.code().unwrap_or(-1));
    }
    Ok(true)
}

/// Interactive shell: rustyline gives line editing and persistent history.
fn shell_interactive(exe: &Path, prefix: &[&str], quiet: bool) -> anyhow::Result<()> {
    use rustyline::error::ReadlineError;
    let history = config::data_dir().join("shell_history.txt");
    if let Some(parent) = history.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut editor = complete::editor()?;
    let _ = editor.load_history(&history);
    if !quiet {
        println!("Line editing on. History: {}", history.display());
    }
    loop {
        match editor.readline("anax> ") {
            Ok(line) => {
                let _ = editor.add_history_entry(line.as_str());
                if !shell_line(exe, prefix, &line)? {
                    break;
                }
            }
            Err(ReadlineError::Interrupted) => continue,
            Err(ReadlineError::Eof) => break,
            Err(e) => return Err(e.into()),
        }
    }
    let _ = editor.save_history(&history);
    Ok(())
}

/// Split one shell line into words with single/double quotes and backslash
/// escapes. Unmatched quotes are tolerated: the rest of the line is one word.
fn shell_tokens(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                } else if c == '\\' && q == '"' {
                    if let Some(n) = chars.next() {
                        cur.push(n);
                    }
                } else {
                    cur.push(c);
                }
            }
            None => match c {
                '\'' | '"' => {
                    quote = Some(c);
                    started = true;
                }
                '\\' => {
                    if let Some(n) = chars.next() {
                        cur.push(n);
                        started = true;
                    }
                }
                c if c.is_whitespace() => {
                    if started || !cur.is_empty() {
                        out.push(std::mem::take(&mut cur));
                        started = false;
                    }
                }
                c => {
                    cur.push(c);
                    started = true;
                }
            },
        }
    }
    if started || !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn kv_cmd(engine: &engine::state::EngineConfig, cmd: KvCmd) -> anyhow::Result<()> {
    match cmd {
        KvCmd::Open {
            model,
            n_ctx,
            n_batch,
            n_seq_max,
            threads,
        } => {
            let mut pairs = vec![("model", Json::Str(model))];
            if let Some(v) = n_ctx {
                pairs.push(("nCtx", j_num(v as f64)));
            }
            if let Some(v) = n_batch {
                pairs.push(("nBatch", j_num(v as f64)));
            }
            if let Some(v) = n_seq_max {
                pairs.push(("nSeqMax", j_num(v as f64)));
            }
            if let Some(v) = threads {
                pairs.push(("threads", j_num(v as f64)));
            }
            commands::runtime::post(engine, "/api/kv/open", j_obj(pairs))
        }
        KvCmd::Fork { name, parent } => {
            let mut pairs = vec![("name", Json::Str(name))];
            if let Some(parent) = parent {
                pairs.push(("parent", Json::Str(parent)));
            }
            commands::runtime::post(engine, "/api/kv/fork", j_obj(pairs))
        }
        KvCmd::Decode { name, token, pos } => commands::runtime::post(
            engine,
            "/api/kv/decode",
            j_obj(vec![
                ("name", Json::Str(name)),
                ("token", j_num(token as f64)),
                ("pos", j_num(pos as f64)),
            ]),
        ),
        KvCmd::Snapshot { name } => commands::runtime::post(
            engine,
            "/api/kv/snapshot",
            j_obj(vec![("name", Json::Str(name))]),
        ),
        KvCmd::Rollback { name } => commands::runtime::post(
            engine,
            "/api/kv/rollback",
            j_obj(vec![("name", Json::Str(name))]),
        ),
        KvCmd::Evict { name } => commands::runtime::post(
            engine,
            "/api/kv/evict",
            j_obj(vec![("name", Json::Str(name))]),
        ),
        KvCmd::Close => commands::runtime::post(engine, "/api/kv/close", Json::Null),
        KvCmd::Show => commands::runtime::get(engine, "/api/kv"),
    }
}

#[cfg(test)]
mod shell_tests {
    use super::*;

    #[test]
    fn splits_words_quotes_and_escapes() {
        assert_eq!(
            shell_tokens("plan --task \"read the notes\" --dry-run"),
            vec!["plan", "--task", "read the notes", "--dry-run"]
        );
        assert_eq!(
            shell_tokens("  ask   --inputs 3,9 "),
            vec!["ask", "--inputs", "3,9"]
        );
        assert_eq!(
            shell_tokens("sense --kind text --input 'a b'"),
            vec!["sense", "--kind", "text", "--input", "a b"]
        );
        assert_eq!(
            shell_tokens("plan --task \"unterminated"),
            vec!["plan", "--task", "unterminated"]
        );
        assert_eq!(shell_tokens("   "), Vec::<String>::new());
    }
}
