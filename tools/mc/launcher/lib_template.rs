#[path = "error.rs"]
pub mod error;
#[path = "@SRC@/config.rs"]
pub mod config;
#[path = "@SRC@/util.rs"]
pub mod util;
#[path = "@SRC@/engine/mod.rs"]
pub mod engine;
#[path = "@SRC@/progress.rs"]
pub mod progress;
#[path = "@SRC@/session.rs"]
pub mod session;
pub mod platform {
    pub const DEFAULT_JVM_ARGS: &str = "";
    pub fn data_root() -> std::path::PathBuf {
        dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from(".")).join(".fleilauncher")
    }
    pub fn default_ram_mb() -> u32 { 4096 }
}
pub mod java {
    pub use crate::launch::ensure_java;
}
pub mod modrinth {
    pub fn client() -> &'static reqwest::Client {
        static C: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
        C.get_or_init(|| reqwest::Client::builder().user_agent("flsp-test").build().unwrap())
    }
}
pub mod auth {
    #[derive(Clone)]
    pub struct Account { pub name: String, pub uuid: String, pub kind: String, pub xuid: String }
    pub async fn refresh_mc_token(_u: &str) -> Result<String, String> { Err("stub".into()) }
    pub fn get_mc_token(_u: &str) -> Result<String, String> { Err("stub".into()) }
}
pub mod launch;
