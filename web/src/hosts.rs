//! The configured hosts: each one's SSH connection and the agent core on it.

use std::sync::Arc;

use indexmap::IndexMap;

use crate::config::HostConfig;
use crate::host_keys::HostKeys;
use crate::known_hosts::KnownHostsFile;
use crate::ssh::{SshHost, SshLogin};

/// One configured host: its SSH connection, the agent core on it, and what
/// was read there.
pub struct Host {
    pub config: HostConfig,
    pub ssh: Arc<SshHost>,
}

impl Host {
    pub fn new(config: &HostConfig, known_hosts: &Arc<KnownHostsFile>) -> Host {
        let login = match &config.private_key {
            Some(path) => SshLogin::KeyFile {
                user: config.user.clone(),
                path: path.clone(),
                passphrase: config.passphrase.clone(),
            },
            None => SshLogin::Password {
                user: config.user.clone(),
                password: config.password.clone().unwrap_or_default(),
            },
        };
        let host_keys = match &config.host_key {
            Some(fingerprint) => HostKeys::Pinned(fingerprint.clone()),
            None => HostKeys::Known(known_hosts.clone()),
        };
        let ssh = SshHost::new(
            &config.id,
            &config.name,
            &config.address,
            config.port,
            login,
            host_keys,
            config.herdr,
        );
        Host {
            config: config.clone(),
            ssh: Arc::new(ssh),
        }
    }

    pub fn close(&self) {
        self.ssh.close();
    }
}

/// Every configured host, in the config file's order.
pub struct Hosts {
    by_id: IndexMap<String, Arc<Host>>,
}

impl Hosts {
    pub fn new(configs: &[HostConfig], known_hosts: Arc<KnownHostsFile>) -> Hosts {
        let by_id = configs
            .iter()
            .map(|config| (config.id.clone(), Arc::new(Host::new(config, &known_hosts))))
            .collect();
        Hosts { by_id }
    }

    pub fn all(&self) -> impl Iterator<Item = &Arc<Host>> {
        self.by_id.values()
    }

    pub fn get(&self, id: &str) -> Option<&Arc<Host>> {
        self.by_id.get(id)
    }

    pub fn close(&self) {
        for host in self.by_id.values() {
            host.close();
        }
    }
}
