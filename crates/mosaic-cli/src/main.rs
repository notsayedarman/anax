//! Compact Mosaic local CLI. M1: readiness report and VRAM budget check.

mod doctor;
mod env_cmds;
mod feed_cmd;
mod image_cmds;
mod model_cmds;
mod plan_cmd;
mod serve_branch;
mod serve_cmd;
mod serve_env;
mod serve_image;
mod serve_methods;
mod serve_sense;
mod serve_state;
mod sense_cmd;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("doctor") => doctor::doctor(),
        Some("budget") => doctor::budget(&args[1..]),
        Some("image") => image_cmds::image(&args[1..]),
        Some("assimilate") => image_cmds::assimilate_cmd(&args[1..]),
        Some("assimilate-text") => image_cmds::assimilate_text_cmd(&args[1..]),
        Some("apply-text") => image_cmds::apply_text_cmd(&args[1..]),
        Some("ask") => image_cmds::ask(&args[1..]),
        Some("draw") => image_cmds::draw_cmd(&args[1..]),
        Some("ablate") => image_cmds::ablate(&args[1..]),
        Some("ablate-image") => image_cmds::ablate_image_cmd(&args[1..]),
        Some("sense") => sense_cmd::sense_cmd(&args[1..]),
        Some("plan") => plan_cmd::plan_cmd(&args[1..]),
        Some("gguf") => model_cmds::gguf_cmd(&args[1..]),
        Some("feed") => feed_cmd::feed_cmd(&args[1..]),
        Some("progress") => feed_cmd::progress_cmd(&args[1..]),
        Some("jepa") => model_cmds::jepa_cmd(&args[1..]),
        Some("env") => env_cmds::env_cmd(&args[1..]),
        Some("discover") => env_cmds::discover_cmd(&args[1..]),
        Some("methods") => env_cmds::methods_cmd(&args[1..]),
        Some("learn") => env_cmds::learn_cmd(&args[1..]),
        Some("learn-options") => env_cmds::learn_options_cmd(&args[1..]),
        Some("learn-multi") => env_cmds::learn_multi_cmd(&args[1..]),
        Some("map") => env_cmds::map_cmd(&args[1..]),
        Some("map-image") => env_cmds::map_image_cmd(&args[1..]),
        Some("measure") => model_cmds::measure_cmd(&args[1..]),
        Some("serve") => serve_cmd::serve_cmd(&args[1..]),
        _ => {
            eprintln!(
                "usage: mosaic-cli doctor | budget [--required-mib N] [--reserve-mib N] | image init|show|verify PATH | assimilate --dataset CSV --image PATH [--max-nodes N] | ask --image PATH --inputs 1,2 | draw --image PATH --out FILE.svg | ablate [--methods N] [--queries N] [--repeats N] | sense --kind text|vision|hearing|speech --input INPUT [--output FILE] | plan --task TEXT [--dry-run] [--confirm] [--n N] [--base DIR] | map [--env-id ID] [--episodes N] [--max-steps N] [--map-size N] [--seed N] [--show] | map-image save|load --image PATH [--compartment C]"
            );
            std::process::exit(2);
        }
    }
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}
