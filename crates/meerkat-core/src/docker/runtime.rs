//! Container runtime abstraction (plan D4): Docker via Bollard is the v1
//! implementation; Podman is detected and reported, with the same trait as
//! the future compat-socket implementation point.

use crate::{MeerkatError, Result};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContainerInfo {
    pub id: String,
    pub name: String,
    pub image: String,
    pub state: String,
    pub ports: Vec<String>,
    pub managed_by_meerkat: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceSpec {
    pub kind: String, // postgres|mysql|mariadb|mongo|redis|valkey|nginx|caddy|app
    pub version: String,
    pub container_name: String,
    pub host_port: u16,
    pub env: Vec<(String, String)>,
}

/// Default image + port table for the Local Docker Environments sidebar (§2.5).
pub fn default_image(spec: &ServiceSpec) -> String {
    let pinned = if spec.version.is_empty() {
        "latest".to_string()
    } else {
        spec.version.clone()
    };
    match spec.kind.as_str() {
        "postgres" => format!("postgres:{pinned}"),
        "mysql" => format!("mysql:{pinned}"),
        "mariadb" => format!("mariadb:{pinned}"),
        "mongo" | "mongodb" => format!("mongo:{pinned}"),
        "redis" => format!("redis:{pinned}"),
        "valkey" => format!("valkey/valkey-server:{pinned}"),
        "nginx" => format!("nginx:{pinned}"),
        "caddy" => format!("caddy:{pinned}"),
        other => other.to_string(),
    }
}

pub fn default_port(kind: &str) -> u16 {
    match kind {
        "postgres" => 5432,
        "mysql" | "mariadb" => 3306,
        "mongo" | "mongodb" => 27017,
        "redis" | "valkey" => 6379,
        "nginx" => 80,
        "caddy" => 80,
        _ => 8080,
    }
}

pub const MANAGED_LABEL: &str = "meerkatguard.managed=1";

#[async_trait]
pub trait ContainerRuntime: Send + Sync {
    async fn ping(&self) -> Result<String>;
    async fn list(&self) -> Result<Vec<ContainerInfo>>;
    async fn create_and_start(&self, spec: &ServiceSpec) -> Result<String>;
    async fn start(&self, id: &str) -> Result<()>;
    async fn stop(&self, id: &str) -> Result<()>;
    async fn pause(&self, id: &str) -> Result<()>;
    async fn unpause(&self, id: &str) -> Result<()>;
    async fn remove(&self, id: &str) -> Result<()>;
    async fn logs(&self, id: &str, tail: usize) -> Result<String>;
}

/// Bollard (Docker API) implementation.
#[cfg(feature = "docker")]
pub struct BollardRuntime {
    docker: bollard::Docker,
}

#[cfg(feature = "docker")]
impl BollardRuntime {
    pub fn connect() -> Result<Self> {
        let docker = bollard::Docker::connect_with_local_defaults()
            .map_err(|e| MeerkatError::Db(format!("docker connect: {e}")))?;
        Ok(Self { docker })
    }
}

#[cfg(feature = "docker")]
#[async_trait]
impl ContainerRuntime for BollardRuntime {
    async fn ping(&self) -> Result<String> {
        let v = self
            .docker
            .version()
            .await
            .map_err(|e| MeerkatError::Db(e.to_string()))?;
        Ok(v.version.unwrap_or_default())
    }
    async fn list(&self) -> Result<Vec<ContainerInfo>> {
        use bollard::container::ListContainersOptions;
        let list = self
            .docker
            .list_containers(Some(ListContainersOptions::<String> {
                all: true,
                ..Default::default()
            }))
            .await
            .map_err(|e| MeerkatError::Db(e.to_string()))?;
        Ok(list
            .into_iter()
            .map(|c| {
                let managed = c
                    .labels
                    .as_ref()
                    .map(|l| l.get("meerkatguard.managed") == Some(&"1".to_string()))
                    .unwrap_or(false);
                ContainerInfo {
                    id: c.id.unwrap_or_default(),
                    name: c
                        .names
                        .and_then(|n| n.into_iter().next())
                        .unwrap_or_default()
                        .trim_start_matches('/')
                        .to_string(),
                    image: c.image.unwrap_or_default(),
                    state: c.state.unwrap_or_default(),
                    ports: c
                        .ports
                        .unwrap_or_default()
                        .iter()
                        .map(|p| format!("{:?}", p))
                        .collect(),
                    managed_by_meerkat: managed,
                }
            })
            .collect())
    }
    async fn create_and_start(&self, spec: &ServiceSpec) -> Result<String> {
        use bollard::container::{Config, CreateContainerOptions};
        use bollard::models::{HostConfig, PortBinding};
        let image = default_image(spec);
        // Pull first (no-op if present locally).
        {
            use bollard::image::CreateImageOptions;
            let mut stream = self.docker.create_image(
                Some(CreateImageOptions {
                    from_image: image.clone(),
                    ..Default::default()
                }),
                None,
                None,
            );
            while let Some(item) = futures_util::StreamExt::next(&mut stream).await {
                item.map_err(|e| MeerkatError::Db(e.to_string()))?;
            }
        }
        let env: Vec<String> = spec.env.iter().map(|(k, v)| format!("{k}={v}")).collect();
        let exposed_key = format!("{}/tcp", default_port(&spec.kind));
        let mut port_bindings = std::collections::HashMap::new();
        port_bindings.insert(
            exposed_key.clone(),
            Some(vec![PortBinding {
                host_ip: Some("127.0.0.1".into()),
                host_port: Some(spec.host_port.to_string()),
            }]),
        );
        let mut exposed_ports = std::collections::HashMap::new();
        exposed_ports.insert(exposed_key, std::collections::HashMap::new());
        let config = Config::<String> {
            image: Some(image),
            env: Some(env),
            labels: Some(
                [("meerkatguard.managed".to_string(), "1".to_string())]
                    .into_iter()
                    .collect(),
            ),
            exposed_ports: Some(exposed_ports),
            host_config: Some(HostConfig {
                port_bindings: Some(port_bindings),
                ..Default::default()
            }),
            ..Default::default()
        };
        let opts = CreateContainerOptions::<String> {
            name: spec.container_name.clone(),
            platform: None,
        };
        let created = self
            .docker
            .create_container(Some(opts), config)
            .await
            .map_err(|e| MeerkatError::Db(e.to_string()))?;
        self.docker
            .start_container(
                &created.id,
                None::<bollard::container::StartContainerOptions<String>>,
            )
            .await
            .map_err(|e| MeerkatError::Db(e.to_string()))?;
        Ok(created.id)
    }
    async fn start(&self, id: &str) -> Result<()> {
        self.docker
            .start_container(
                id,
                None::<bollard::container::StartContainerOptions<String>>,
            )
            .await
            .map_err(|e| MeerkatError::Db(e.to_string()))?;
        Ok(())
    }
    async fn stop(&self, id: &str) -> Result<()> {
        self.docker
            .stop_container(
                id,
                Some(bollard::container::StopContainerOptions::default()),
            )
            .await
            .map_err(|e| MeerkatError::Db(e.to_string()))?;
        Ok(())
    }
    async fn pause(&self, id: &str) -> Result<()> {
        self.docker
            .pause_container(id)
            .await
            .map_err(|e| MeerkatError::Db(e.to_string()))?;
        Ok(())
    }
    async fn unpause(&self, id: &str) -> Result<()> {
        self.docker
            .unpause_container(id)
            .await
            .map_err(|e| MeerkatError::Db(e.to_string()))?;
        Ok(())
    }
    async fn remove(&self, id: &str) -> Result<()> {
        self.docker
            .remove_container(
                id,
                Some(bollard::container::RemoveContainerOptions {
                    force: true,
                    link: false,
                    v: false,
                }),
            )
            .await
            .map_err(|e| MeerkatError::Db(e.to_string()))?;
        Ok(())
    }
    async fn logs(&self, id: &str, tail: usize) -> Result<String> {
        use bollard::container::LogsOptions;
        let mut stream = self.docker.logs(
            id,
            Some(LogsOptions {
                stdout: true,
                stderr: true,
                tail: tail.to_string(),
                ..Default::default()
            }),
        );
        let mut out = String::new();
        while let Some(item) = futures_util::StreamExt::next(&mut stream).await {
            match item {
                Ok(frame) => {
                    let bytes = frame.into_bytes();
                    out.push_str(&String::from_utf8_lossy(&bytes));
                }
                Err(e) => return Err(MeerkatError::Db(e.to_string())),
            }
        }
        Ok(crate::security::redact_secrets(&out))
    }
}

#[cfg(feature = "docker")]
impl BollardRuntime {
    /// Pull an image by exact `name:tag` (no-op when already latest locally).
    pub async fn pull_image(&self, image: &str) -> Result<()> {
        use bollard::image::CreateImageOptions;
        use futures_util::StreamExt;
        let mut stream = self.docker.create_image(
            Some(CreateImageOptions {
                from_image: image.to_string(),
                ..Default::default()
            }),
            None,
            None,
        );
        while let Some(item) = stream.next().await {
            item.map_err(|e| MeerkatError::Db(e.to_string()))?;
        }
        Ok(())
    }

    /// Run a command inside a container (argv, no shell unless the caller
    /// explicitly passes ["sh","-c",...]). Returns combined stdout+stderr.
    /// Used by seeding (psql/mysql clients) on MeerkatGuard-managed containers.
    pub async fn exec_in_container(&self, container: &str, cmd: Vec<String>) -> Result<String> {
        use bollard::exec::{CreateExecOptions, StartExecOptions};
        #[allow(unused_imports)]
        use futures_util::StreamExt;
        let created = self
            .docker
            .create_exec(
                container,
                CreateExecOptions {
                    attach_stdout: Some(true),
                    attach_stderr: Some(true),
                    cmd: Some(cmd),
                    ..Default::default()
                },
            )
            .await
            .map_err(|e| MeerkatError::Db(e.to_string()))?;
        let results = self
            .docker
            .start_exec(&created.id, None::<StartExecOptions>)
            .await
            .map_err(|e| MeerkatError::Db(e.to_string()))?;
        let mut stream = match results {
            bollard::exec::StartExecResults::Attached { output, .. } => output,
            bollard::exec::StartExecResults::Detached => {
                return Err(MeerkatError::Db("exec started detached".into()))
            }
        };
        let mut out = String::new();
        while let Some(item) = stream.next().await {
            match item {
                Ok(frame) => {
                    let bytes = frame.into_bytes();
                    out.push_str(&String::from_utf8_lossy(&bytes));
                }
                Err(e) => return Err(MeerkatError::Db(e.to_string())),
            }
        }
        let info = self
            .docker
            .inspect_exec(&created.id)
            .await
            .map_err(|e| MeerkatError::Db(e.to_string()))?;
        if let Some(code) = info.exit_code {
            if code != 0 {
                return Err(MeerkatError::Db(format!(
                    "exec exited {code}: {}",
                    crate::security::redact_secrets(&out)
                        .chars()
                        .take(400)
                        .collect::<String>()
                )));
            }
        }
        Ok(crate::security::redact_secrets(&out))
    }
}

/// Podman: detection only in v1 (plan D4). Operations return a clear error
/// pointing at the Docker-compatible socket as the integration path.
pub struct PodmanRuntime;
#[async_trait]
impl ContainerRuntime for PodmanRuntime {
    async fn ping(&self) -> Result<String> {
        let out = tokio::process::Command::new("podman")
            .arg("--version")
            .output()
            .await
            .map_err(|e| MeerkatError::Db(e.to_string()))?;
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }
    async fn list(&self) -> Result<Vec<ContainerInfo>> {
        let out = tokio::process::Command::new("podman")
            .args(["ps", "-a", "--format", "{{.ID}}"])
            .output()
            .await
            .map_err(|e| MeerkatError::Db(e.to_string()))?;
        let ids = String::from_utf8_lossy(&out.stdout);
        Ok(ids
            .lines()
            .filter(|l| !l.is_empty())
            .map(|id| ContainerInfo {
                id: id.trim().into(),
                name: String::new(),
                image: String::new(),
                state: "unknown".into(),
                ports: vec![],
                managed_by_meerkat: false,
            })
            .collect())
    }
    async fn create_and_start(&self, _spec: &ServiceSpec) -> Result<String> {
        Err(MeerkatError::Db("Podman provisioning arrives behind the Docker-compat socket in a later release; use Docker for now".into()))
    }
    async fn start(&self, _id: &str) -> Result<()> {
        self.create_and_start(&ServiceSpec {
            kind: String::new(),
            version: String::new(),
            container_name: String::new(),
            host_port: 0,
            env: vec![],
        })
        .await
        .map(|_| ())
    }
    async fn stop(&self, _id: &str) -> Result<()> {
        Err(MeerkatError::Db(
            "Podman control not wired in v1 (see PodmanRuntime)".into(),
        ))
    }
    async fn pause(&self, _id: &str) -> Result<()> {
        Err(MeerkatError::Db(
            "Podman control not wired in v1 (see PodmanRuntime)".into(),
        ))
    }
    async fn unpause(&self, _id: &str) -> Result<()> {
        Err(MeerkatError::Db(
            "Podman control not wired in v1 (see PodmanRuntime)".into(),
        ))
    }
    async fn remove(&self, _id: &str) -> Result<()> {
        Err(MeerkatError::Db(
            "Podman control not wired in v1 (see PodmanRuntime)".into(),
        ))
    }
    async fn logs(&self, _id: &str, _tail: usize) -> Result<String> {
        Err(MeerkatError::Db("Podman logs not wired in v1".into()))
    }
}

/// Deterministic synthetic-data generator for seeding test DBs (plan §2.5).
/// Seeded RNG → reproducible datasets, batched INSERT statements generated
/// for the *MeerkatGuard-owned* container only (caller verifies label).
pub fn synthetic_seed_sql(table: &str, columns: &[String], rows: usize, seed: u64) -> String {
    use rand::{Rng, SeedableRng};
    let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
    let words = [
        "alpha", "bravo", "meerkat", "guard", "test", "seed", "record", "sample",
    ];
    let mut sql = String::new();
    let mut values = Vec::new();
    for i in 0..rows {
        let mut row = Vec::new();
        for col in columns {
            let lower = col.to_ascii_lowercase();
            if lower.contains("email") {
                row.push(format!("'user{}@example.test'", i));
            } else if lower.contains("name") || lower.contains("title") {
                row.push(format!("'{}-{}'", words[rng.gen_range(0..words.len())], i));
            } else if lower.contains("price") || lower.contains("amount") {
                row.push(format!("{:.2}", rng.gen_range(100..100000) as f64 / 100.0));
            } else if lower.contains("id") && col.eq_ignore_ascii_case("id") {
                row.push(format!("{}", i + 1));
            } else {
                row.push(format!("{}", rng.gen_range(0..1_000_000)));
            }
        }
        values.push(format!("({})", row.join(",")));
    }
    sql.push_str(&format!(
        "INSERT INTO {} ({}) VALUES\n{};",
        table,
        columns.join(","),
        values.join(",\n")
    ));
    sql
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn images_and_ports() {
        let s = ServiceSpec {
            kind: "postgres".into(),
            version: "16".into(),
            container_name: "mg-pg".into(),
            host_port: 5433,
            env: vec![],
        };
        assert_eq!(default_image(&s), "postgres:16");
        assert_eq!(default_port("redis"), 6379);
    }
    #[test]
    fn seed_sql_is_deterministic() {
        let a = synthetic_seed_sql("users", &["id".into(), "email".into()], 3, 42);
        let b = synthetic_seed_sql("users", &["id".into(), "email".into()], 3, 42);
        assert_eq!(a, b);
        assert!(a.contains("user0@example.test"));
    }
}
