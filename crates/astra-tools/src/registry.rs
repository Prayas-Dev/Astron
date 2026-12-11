use crate::builtin::SystemInfoTool;
use crate::platform_tools::{
    AppCloseTool, AppOpenTool, ScreenshotTakeTool, VolumeSetTool, WindowListTool,
    WorkspaceSwitchTool,
};
use crate::tool::Tool;
use astra_platform::Platform;
use std::collections::BTreeMap;
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RegistryError {
    #[error("tool '{0}' is already registered")]
    DuplicateTool(String),
}

#[derive(Default)]
pub struct Registry {
    tools: BTreeMap<String, Arc<dyn Tool>>,
}

impl Registry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Lazily constructs a registry populated with built-in and platform-backed tools.
    pub fn with_builtins() -> Self {
        Self::with_platform(astra_platform::detect())
    }

    /// Lazily constructs a registry using the provided `Platform` adapter.
    pub fn with_platform(platform: Arc<dyn Platform>) -> Self {
        let mut reg = Self::new();
        reg.register(Arc::new(SystemInfoTool::new()))
            .expect("unique builtin system.info");
        reg.register(Arc::new(AppOpenTool::new(platform.clone())))
            .expect("unique builtin app.open");
        reg.register(Arc::new(AppCloseTool::new(platform.clone())))
            .expect("unique builtin app.close");
        reg.register(Arc::new(WindowListTool::new(platform.clone())))
            .expect("unique builtin window.list");
        reg.register(Arc::new(WorkspaceSwitchTool::new(platform.clone())))
            .expect("unique builtin workspace.switch");
        reg.register(Arc::new(VolumeSetTool::new(platform.clone())))
            .expect("unique builtin volume.set");
        reg.register(Arc::new(ScreenshotTakeTool::new(platform)))
            .expect("unique builtin screenshot.take");
        reg
    }

    pub fn register(&mut self, tool: Arc<dyn Tool>) -> Result<(), RegistryError> {
        let name = tool.spec().name.clone();
        if self.tools.contains_key(&name) {
            return Err(RegistryError::DuplicateTool(name));
        }
        self.tools.insert(name, tool);
        Ok(())
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn Tool>> {
        self.tools.get(name).cloned()
    }

    pub fn list(&self) -> Vec<&crate::tool::ToolSpec> {
        self.tools.values().map(|t| t.spec()).collect()
    }
}
