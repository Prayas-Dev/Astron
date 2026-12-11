pub mod builtin;
pub mod executor;
pub mod platform_tools;
pub mod registry;
pub mod tool;

pub use builtin::SystemInfoTool;
pub use executor::{Executor, RunOutcome, RunResult};
pub use platform_tools::{
    AppCloseTool, AppOpenTool, ScreenshotTakeTool, VolumeSetTool, WindowListTool,
    WorkspaceSwitchTool,
};
pub use registry::{Registry, RegistryError};
pub use tool::{Tool, ToolError, ToolOutput, ToolSpec, Trust, Untrusted, Verification};
