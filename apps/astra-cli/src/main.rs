use astra_core::{
    detect_capabilities, init_logging, AstraConfig, Capabilities, RouteResult, Router,
};
use astra_permissions::{
    Action, ApprovalProvider, ApprovalRequest, AuditLog, Decision, EmergencyStop, Policy, RiskLevel,
};
use astra_tools::{Executor, Registry, RunOutcome};
use clap::{Parser, Subcommand};
use serde::Serialize;
use std::io::{self, BufRead, Write};
use std::process::ExitCode;
use std::time::Instant;

#[derive(Debug, Parser)]
#[command(
    name = "astra",
    version,
    about = "Lightweight local-first desktop agent"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Inspect host hardware, desktop session, and tool availability
    Doctor {
        /// Output machine-readable JSON
        #[arg(long)]
        json: bool,
    },
    /// Inspect registered tools
    Tools {
        #[command(subcommand)]
        command: ToolsCommands,
    },
    /// Execute a registered tool through the permission engine
    Run {
        /// Tool name (e.g. system.info)
        tool: String,
        /// JSON arguments object
        #[arg(long, default_value = "{}")]
        args: String,
    },
    /// Route a natural-language request locally and optionally execute it
    Ask {
        /// User request text
        text: String,
        /// Route and print the proposed action without executing
        #[arg(long)]
        dry_run: bool,
    },
    /// Benchmark local router throughput over 10,000 mixed phrases
    #[command(hide = true)]
    BenchRoute,
}

#[derive(Debug, Subcommand)]
enum ToolsCommands {
    /// List available tools with risk level and timeout
    List,
}

#[derive(Debug, Serialize)]
struct DoctorReport {
    local_first: bool,
    ai_enabled: bool,
    voice_enabled: bool,
    vision_enabled: bool,
    capabilities: Capabilities,
}

struct StdinApprovalProvider;

impl ApprovalProvider for StdinApprovalProvider {
    fn request(&self, req: &ApprovalRequest) -> Decision {
        let stderr = io::stderr();
        let mut err = stderr.lock();
        let _ = writeln!(err, "\nApproval required:");
        let _ = writeln!(err, "  Tool:   {}", req.tool);
        let _ = writeln!(err, "  Risk:   {:?} ({})", req.risk, req.risk.as_u8());
        let _ = writeln!(err, "  Hash:   {}", req.action_hash);
        let _ = writeln!(err, "  Args:   {}", req.args);
        let _ = writeln!(err, "  Reason: {}", req.reason);

        if req.risk == RiskLevel::Critical {
            let _ = write!(err, "Type exact tool name '{}' to approve: ", req.tool);
            let _ = err.flush();
            let mut line = String::new();
            if io::stdin().lock().read_line(&mut line).is_err() {
                return Decision::Deny;
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                Decision::Deny
            } else {
                Decision::ApproveTyped(trimmed.to_string())
            }
        } else {
            let _ = write!(err, "Approve? [y/N]: ");
            let _ = err.flush();
            let mut line = String::new();
            if io::stdin().lock().read_line(&mut line).is_err() {
                return Decision::Deny;
            }
            let trimmed = line.trim().to_ascii_lowercase();
            if trimmed == "y" || trimmed == "yes" {
                Decision::Approve
            } else {
                Decision::Deny
            }
        }
    }
}

fn install_ctrlc_handler() {
    #[cfg(windows)]
    {
        extern "system" fn handler(_ctrl_type: u32) -> i32 {
            EmergencyStop::global().trip();
            1
        }
        extern "system" {
            fn SetConsoleCtrlHandler(handler: extern "system" fn(u32) -> i32, add: i32) -> i32;
        }
        unsafe {
            let _ = SetConsoleCtrlHandler(handler, 1);
        }
    }

    #[cfg(unix)]
    {
        extern "C" fn handler(_sig: i32) {
            EmergencyStop::global().trip();
        }
        extern "C" {
            fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
        }
        const SIGINT: i32 = 2;
        unsafe {
            let _ = signal(SIGINT, handler);
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    let config = match AstraConfig::load_default() {
        Ok(cfg) => cfg,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::FAILURE;
        }
    };

    if let Err(err) = init_logging(&config.general.log_level) {
        eprintln!("error: {err}");
        return ExitCode::FAILURE;
    }

    match cli.command {
        Commands::Doctor { json } => {
            tracing::debug!("running astra doctor");
            let report = DoctorReport {
                local_first: config.general.local_first,
                ai_enabled: config.capabilities.enable_ai,
                voice_enabled: config.capabilities.enable_voice,
                vision_enabled: config.capabilities.enable_vision,
                capabilities: detect_capabilities(),
            };

            if json {
                match serde_json::to_string_pretty(&report) {
                    Ok(rendered) => println!("{rendered}"),
                    Err(err) => {
                        eprintln!("error: failed to serialize doctor report: {err}");
                        return ExitCode::FAILURE;
                    }
                }
            } else {
                print!("{}", format_doctor_text(&report));
            }
            ExitCode::SUCCESS
        }
        Commands::Tools { command } => match command {
            ToolsCommands::List => {
                let registry = Registry::with_builtins();
                println!("{:<18} {:<16} {:<10}", "NAME", "RISK", "TIMEOUT");
                for spec in registry.list() {
                    println!(
                        "{:<18} {:<16} {}ms",
                        spec.name,
                        format!("{:?} ({})", spec.risk, spec.risk.as_u8()),
                        spec.timeout.as_millis()
                    );
                }
                ExitCode::SUCCESS
            }
        },
        Commands::Run { tool, args } => {
            let parsed_args: serde_json::Value = match serde_json::from_str(&args) {
                Ok(v) => v,
                Err(err) => {
                    eprintln!("error: invalid JSON args: {err}");
                    return ExitCode::FAILURE;
                }
            };
            execute_action(Action::new(tool, parsed_args))
        }
        Commands::Ask { text, dry_run } => {
            let router = Router::load_default();
            match router.route(&text) {
                RouteResult::Matched {
                    tool, args, rule, ..
                } => {
                    println!("proposed: tool={tool} args={args} (rule={rule})");
                    if dry_run {
                        ExitCode::SUCCESS
                    } else {
                        execute_action(Action::new(tool, args))
                    }
                }
                RouteResult::Ambiguous(candidates) => {
                    println!("ambiguous request; candidates:");
                    for c in candidates {
                        println!("  - tool={} args={} (rule={})", c.tool, c.args, c.rule);
                    }
                    ExitCode::SUCCESS
                }
                RouteResult::NoMatch => {
                    println!("no local rule matched (the planner is not available yet)");
                    ExitCode::SUCCESS
                }
            }
        }
        Commands::BenchRoute => {
            let router = Router::load_default();
            let phrases = [
                "open firefox",
                "please open browser",
                "launch kitty",
                "set volume to 30",
                "go to workspace 3",
                "list windows",
                "take screenshot",
                "close firefox",
                "set volume to abc",
                "what is the weather in tokyo",
            ];
            let iterations = 10_000usize;
            let start = Instant::now();
            let mut matched = 0usize;
            for i in 0..iterations {
                let res = router.route(phrases[i % phrases.len()]);
                if matches!(res, RouteResult::Matched { .. }) {
                    matched += 1;
                }
            }
            let elapsed = start.elapsed();
            let avg_us = elapsed.as_secs_f64() * 1_000_000.0 / (iterations as f64);
            println!(
                "bench-route: iterations={iterations} matched={matched} total_ms={:.2} avg_us={avg_us:.3}",
                elapsed.as_secs_f64() * 1000.0
            );
            ExitCode::SUCCESS
        }
    }
}

fn execute_action(action: Action) -> ExitCode {
    install_ctrlc_handler();
    let registry = Registry::with_builtins();
    let executor = Executor::new(
        registry,
        Policy::default(),
        AuditLog::new(AuditLog::default_path()),
    );
    let result = executor.run(action, &StdinApprovalProvider);

    match result.outcome {
        RunOutcome::Completed {
            output,
            verification,
        } => {
            println!("{}", output.text);
            eprintln!(
                "status: {:?} (hash={}, duration={}ms)",
                verification, result.action_hash, result.duration_ms
            );
            ExitCode::SUCCESS
        }
        RunOutcome::NotFound(name) => {
            eprintln!("error: unknown tool '{name}'");
            ExitCode::FAILURE
        }
        RunOutcome::InvalidArgs(msg) => {
            eprintln!("error: invalid args: {msg}");
            ExitCode::FAILURE
        }
        RunOutcome::Refused(msg) => {
            eprintln!("refused: {msg}");
            ExitCode::FAILURE
        }
        RunOutcome::Denied => {
            eprintln!("denied: action not approved (hash={})", result.action_hash);
            ExitCode::FAILURE
        }
        RunOutcome::TimedOut => {
            eprintln!("error: tool timed out (hash={})", result.action_hash);
            ExitCode::FAILURE
        }
        RunOutcome::ExecutionFailed(msg) => {
            eprintln!("error: execution failed: {msg}");
            ExitCode::FAILURE
        }
    }
}

fn format_doctor_text(report: &DoctorReport) -> String {
    let caps = &report.capabilities;
    let mut s = String::new();
    s.push_str("Astra Doctor\n");
    s.push_str("============\n");
    s.push_str(&format!(
        "Mode:    local_first={} ai={} voice={} vision={}\n",
        report.local_first, report.ai_enabled, report.voice_enabled, report.vision_enabled
    ));
    s.push_str(&format!(
        "OS:      {} {} ({}, {})\n",
        caps.os.name, caps.os.version, caps.os.arch, caps.os.family
    ));
    s.push_str(&format!(
        "CPU:     {} ({} physical / {} logical cores)\n",
        caps.cpu.model, caps.cpu.physical_cores, caps.cpu.logical_cores
    ));
    s.push_str(&format!(
        "Memory:  {} MiB available / {} MiB total\n",
        caps.memory.available_mib(),
        caps.memory.total_mib()
    ));
    s.push_str("Session:\n");
    s.push_str(&format!(
        "  XDG_SESSION_TYPE:            {}\n",
        caps.session
            .xdg_session_type
            .as_deref()
            .unwrap_or("<unset>")
    ));
    s.push_str(&format!(
        "  XDG_CURRENT_DESKTOP:         {}\n",
        caps.session
            .xdg_current_desktop
            .as_deref()
            .unwrap_or("<unset>")
    ));
    s.push_str(&format!(
        "  WAYLAND_DISPLAY:             {}\n",
        caps.session.wayland_display.as_deref().unwrap_or("<unset>")
    ));
    s.push_str(&format!(
        "  HYPRLAND_INSTANCE_SIGNATURE: {}\n",
        caps.session
            .hyprland_instance_signature
            .as_deref()
            .unwrap_or("<unset>")
    ));
    s.push_str("Tools:\n");
    for tool in &caps.tools {
        match &tool.path {
            Some(path) => s.push_str(&format!(
                "  [ok]      {:<8} -> {}\n",
                tool.name,
                path.display()
            )),
            None => s.push_str(&format!("  [missing] {}\n", tool.name)),
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn doctor_text_formats_all_sections() {
        let report = DoctorReport {
            local_first: true,
            ai_enabled: false,
            voice_enabled: false,
            vision_enabled: false,
            capabilities: detect_capabilities(),
        };
        let rendered = format_doctor_text(&report);
        assert!(rendered.contains("Astra Doctor"));
        assert!(rendered.contains("OS:"));
        assert!(rendered.contains("CPU:"));
        assert!(rendered.contains("Memory:"));
        assert!(rendered.contains("Session:"));
        assert!(rendered.contains("Tools:"));
        for tool in ["hyprctl", "wtype", "ydotool", "grim", "slurp", "wpctl"] {
            assert!(rendered.contains(tool));
        }
    }
}
