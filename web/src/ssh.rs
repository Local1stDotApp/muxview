//! A host reached over SSH, as the agent core's `AgentHost`: one connection,
//! made when it is first needed, carries every command and file the core asks
//! for, and a connection that died is replaced once before a failure is
//! reported. It keeps the messages, timeouts and order of
//! attempts of the Android app's `SshHost` (sshj, in `android/agent-ssh`), so
//! a page shows the same failure as the app.

use crate::config::{java_io_message, java_path, os_reason};
use crate::host_keys::{
    Fingerprint, HostKeys, KeyType, UnknownHostKey, md5_fingerprint, sha256_fingerprint,
};
use crate::known_hosts::{KnownHosts, KnownHostsFile};
use muxview_core::{AgentError, AgentHost, AgentHostFiles, Result, kt};
use russh::client::{self, AuthResult, Handle};
use russh::keys::{
    Algorithm, EcdsaCurve, HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKey,
    PublicKeyOrCertificate,
};
use russh::{ChannelMsg, Disconnect};
use russh_sftp::client::SftpSession;
use russh_sftp::protocol::{FileAttributes, OpenFlags, StatusCode};
use std::borrow::Cow;
use std::fmt;
use std::future::Future;
use std::net::SocketAddr;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// sshj's connect timeout, as the Android `SshHost` sets it.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// sshj's keep-alive: a request every 30 seconds, given up after five
/// unanswered.
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(30);
const KEEPALIVE_MAX: usize = 5;
/// How long sshj waits for a channel to close after its output ended.
const JOIN_TIMEOUT: Duration = Duration::from_secs(5);
/// sshj's connection and SFTP timeouts.
const CONNECTION_TIMEOUT: Duration = Duration::from_secs(30);
const SFTP_TIMEOUT_SECONDS: u64 = 30;
/// The SFTP write size, as the Android `SshHost` uses.
const CHUNK: usize = 32 * 1024;
const EXHAUSTED: &str = "Exhausted available authentication methods";
/// sshj's words when the connection ends under a command.
const BROKEN: &str = "Broken transport; encountered EOF";
/// The commands and SFTP sessions one connection runs at once; the rest wait
/// their turn. OpenSSH takes ten sessions on a connection (`MaxSessions`) and
/// refuses the next: sixteen session lists asked for at once got six answers
/// that said Herdr could not be reached. A command gives its turn back once
/// its time is up, and waits for one no longer than it may run, so commands
/// the host never ends cannot hold every turn and leave the rest waiting
/// with no answer.
const SESSIONS: usize = 8;

/// The runtime every SSH connection lives on. The agent core blocks, so its
/// calls arrive on plain threads; they hand the network work to this runtime
/// and wait for the answer, whichever runtime (if any) they came from.
static IO: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("ssh-io")
        .enable_all()
        .build()
        // Without it no host can be reached at all; there is nothing to fall
        // back on.
        .expect("the SSH runtime could not start")
});

/// Runs `future` on the SSH runtime and blocks until it is done.
fn on_io<T: Send + 'static>(future: impl Future<Output = T> + Send + 'static) -> Option<T> {
    let (sender, receiver) = std::sync::mpsc::channel();
    IO.spawn(async move {
        let _ = sender.send(future.await);
    });
    receiver.recv().ok()
}

fn stopped() -> AgentError {
    AgentError::io("The SSH runtime stopped")
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// How to sign in to a host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SshLogin {
    Password {
        user: String,
        password: String,
    },
    /// A private key's text, OpenSSH or PEM.
    Key {
        user: String,
        key: String,
        passphrase: Option<String>,
    },
    /// A private key file this process can read.
    KeyFile {
        user: String,
        path: String,
        passphrase: Option<String>,
    },
}

impl SshLogin {
    pub fn user(&self) -> &str {
        match self {
            SshLogin::Password { user, .. }
            | SshLogin::Key { user, .. }
            | SshLogin::KeyFile { user, .. } => user,
        }
    }
}

/// Why signing in failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectError {
    /// The Android `SshHost`'s words: mostly "Couldn't sign in to NAME
    /// (ADDRESS:PORT): …".
    Failed(String),
    /// Only with [`HostKeys::Asking`]: the host showed a key no one trusted
    /// yet.
    UnknownHostKey(UnknownHostKey),
}

impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConnectError::Failed(message) => f.write_str(message),
            ConnectError::UnknownHostKey(unknown) => unknown.fmt(f),
        }
    }
}

impl std::error::Error for ConnectError {}

impl From<ConnectError> for AgentError {
    /// Both are I/O errors, which the core reports by their message.
    fn from(error: ConnectError) -> AgentError {
        AgentError::io(error.to_string())
    }
}

/// A host reached over SSH, as an [`AgentHost`].
pub struct SshHost {
    id: String,
    name: String,
    address: String,
    port: i32,
    login: SshLogin,
    host_keys: HostKeys,
    uses_herdr: bool,
    client: Mutex<Option<Arc<Connection>>>,
}

impl SshHost {
    pub fn new(
        id: &str,
        name: &str,
        address: &str,
        port: i32,
        login: SshLogin,
        host_keys: HostKeys,
        uses_herdr: bool,
    ) -> SshHost {
        SshHost {
            id: id.to_string(),
            name: name.to_string(),
            address: address.to_string(),
            port,
            login,
            host_keys,
            uses_herdr,
            client: Mutex::new(None),
        }
    }

    /// Signs in now, if not signed in yet: the way to learn early that the
    /// host or the login is wrong.
    pub fn connect(&self) -> std::result::Result<(), ConnectError> {
        self.connected().map(|_| ())
    }

    /// Runs `block` with SFTP on the connection, once more on a new one if
    /// the old one had died. The block may fail in the caller's own terms,
    /// as Setup's refusals do.
    pub fn with_sftp<T, E: From<AgentError>>(
        &self,
        mut block: impl FnMut(&Sftp) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E> {
        self.retrying_once(|connection| {
            let sftp = Sftp::open(connection)?;
            let result = block(&sftp);
            sftp.close();
            result
        })
    }

    pub fn close(&self) {
        if let Some(connection) = lock(&self.client).take() {
            connection.disconnect();
        }
    }

    /// `work` on the open connection; once more on a new one if the old one
    /// had died.
    fn retrying_once<T, E: From<AgentError>>(
        &self,
        mut work: impl FnMut(&Arc<Connection>) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E> {
        let first = self.connected().map_err(AgentError::from)?;
        match work(&first) {
            Ok(value) => Ok(value),
            Err(error) => {
                if first.is_connected() {
                    return Err(error);
                }
                self.drop_connection(&first);
                work(&self.connected().map_err(AgentError::from)?)
            }
        }
    }

    fn drop_connection(&self, dead: &Arc<Connection>) {
        let mut client = lock(&self.client);
        if client
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, dead))
        {
            *client = None;
        }
        drop(client);
        dead.disconnect();
    }

    fn connected(&self) -> std::result::Result<Arc<Connection>, ConnectError> {
        let mut client = lock(&self.client);
        if let Some(connection) = client.as_ref().filter(|it| it.is_connected()) {
            return Ok(connection.clone());
        }
        if let Some(old) = client.take() {
            old.disconnect();
        }
        // The checks are set up before connecting, outside the sign-in's
        // wording: a pinned fingerprint that doesn't parse fails with the
        // JVM's words alone, as sshj reads it there.
        let check = match &self.host_keys {
            HostKeys::Pinned(fingerprint) => Check::Pinned(
                Fingerprint::parse(fingerprint).map_err(|error| ConnectError::Failed(error.0))?,
            ),
            HostKeys::Asking(trusted) => Check::Asking(trusted.clone()),
            HostKeys::Known(file) => Check::Known {
                known: file.verifier(),
                file: file.clone(),
                host: self.address.clone(),
                port: self.port,
            },
        };
        let trusted = match &check {
            Check::Asking(trusted) => Some(trusted.clone()),
            _ => None,
        };
        let seen = Arc::new(Mutex::new(Seen::default()));
        let attempt = Attempt {
            address: self.address.clone(),
            port: self.port,
            login: self.login.clone(),
            algorithms: host_key_algorithms(&check, &self.address, self.port),
            checker: Checker {
                check,
                seen: seen.clone(),
            },
        };
        let result = on_io(attempt.run()).unwrap_or_else(|| Err("The SSH runtime stopped".into()));
        match result {
            Ok(handle) => {
                let connection = Arc::new(Connection {
                    handle,
                    turns: Arc::new(Semaphore::new(SESSIONS)),
                });
                *client = Some(connection.clone());
                Ok(connection)
            }
            Err(message) => {
                if let Some(trusted) = trusted {
                    let shown = lock(&seen).key.as_ref().map(sha256_fingerprint);
                    if let Some(fingerprint) = shown.filter(|it| Some(it) != trusted.as_ref()) {
                        return Err(ConnectError::UnknownHostKey(UnknownHostKey {
                            host: self.name.clone(),
                            fingerprint,
                            changed: trusted.is_some(),
                        }));
                    }
                }
                Err(ConnectError::Failed(format!(
                    "Couldn't sign in to {} ({}:{}): {message}",
                    self.name, self.address, self.port
                )))
            }
        }
    }
}

impl AgentHost for SshHost {
    fn id(&self) -> String {
        self.id.clone()
    }

    fn name(&self) -> String {
        self.name.clone()
    }

    fn uses_herdr(&self) -> bool {
        self.uses_herdr
    }

    fn exec(&self, command: &str, timeout_millis: i64) -> Result<Vec<u8>> {
        self.retrying_once(|connection| {
            let future = exec(
                connection.clone(),
                self.name.clone(),
                command.to_string(),
                timeout_millis,
            );
            on_io(future).ok_or_else(stopped)?.map_err(AgentError::io)
        })
    }

    fn with_files(&self, block: &mut dyn FnMut(&dyn AgentHostFiles) -> Result<()>) -> Result<()> {
        self.with_sftp(|sftp| block(&Files(sftp)))
    }
}

impl Drop for SshHost {
    fn drop(&mut self) {
        self.close();
    }
}

/// One signed-in connection.
struct Connection {
    handle: Handle<Checker>,
    /// A turn for each session open on it (see `SESSIONS`).
    turns: Arc<Semaphore>,
}

impl Connection {
    /// Waits for a turn to open a session; it ends when the turn is dropped.
    async fn turn(&self) -> std::result::Result<OwnedSemaphorePermit, String> {
        self.turns
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| BROKEN.to_string())
    }

    fn is_connected(&self) -> bool {
        !self.handle.is_closed()
    }

    fn disconnect(self: &Arc<Self>) {
        let connection = self.clone();
        IO.spawn(async move {
            let _ = connection
                .handle
                .disconnect(Disconnect::ByApplication, "", "en")
                .await;
        });
    }
}

/// What the host's key is checked against, set up before connecting.
enum Check {
    Pinned(Fingerprint),
    Asking(Option<String>),
    Known {
        file: Arc<KnownHostsFile>,
        known: KnownHosts,
        host: String,
        port: i32,
    },
}

/// What the check saw, for the message after a failure.
#[derive(Default)]
struct Seen {
    key: Option<PublicKey>,
    refused: bool,
    /// The known_hosts file could not be written.
    failure: Option<String>,
}

struct Checker {
    check: Check,
    seen: Arc<Mutex<Seen>>,
}

impl client::Handler for Checker {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server: &PublicKeyOrCertificate,
    ) -> std::result::Result<bool, Self::Error> {
        // No certificate algorithm is offered, so a host never shows one.
        let PublicKeyOrCertificate::PublicKey { key, .. } = server else {
            return Ok(false);
        };
        lock(&self.seen).key = Some(key.clone());
        let accepted = match &self.check {
            Check::Pinned(fingerprint) => fingerprint.matches(key),
            Check::Asking(trusted) => trusted.as_deref() == Some(&*sha256_fingerprint(key)),
            Check::Known {
                file,
                known,
                host,
                port,
            } => match file.verify(known, host, *port, key) {
                Ok(accepted) => accepted,
                Err(error) => {
                    lock(&self.seen).failure = Some(java_io_message(file.path(), &error));
                    false
                }
            },
        };
        lock(&self.seen).refused = !accepted;
        Ok(accepted)
    }
}

/// sshj's host key algorithms that russh also speaks, in sshj's order. Its
/// certificate, security-key and DSA algorithms are left out.
const HOST_KEY_ALGORITHMS: [Algorithm; 7] = [
    Algorithm::Ed25519,
    Algorithm::Ecdsa {
        curve: EcdsaCurve::NistP521,
    },
    Algorithm::Ecdsa {
        curve: EcdsaCurve::NistP384,
    },
    Algorithm::Ecdsa {
        curve: EcdsaCurve::NistP256,
    },
    Algorithm::Rsa {
        hash: Some(HashAlg::Sha512),
    },
    Algorithm::Rsa {
        hash: Some(HashAlg::Sha256),
    },
    Algorithm::Rsa { hash: None },
];

/// The algorithms to offer: with a known_hosts file, every algorithm of a
/// key type already written down for the host comes first, so the host
/// shows the key that is known, as sshj does.
fn host_key_algorithms(check: &Check, address: &str, port: i32) -> Vec<Algorithm> {
    let Check::Known { known, .. } = check else {
        return HOST_KEY_ALGORITHMS.to_vec();
    };
    let known_types: Vec<KeyType> = known
        .existing_algorithms(address, port)
        .iter()
        .map(|name| KeyType::from_name(name))
        .filter(|key_type| *key_type != KeyType::Unknown)
        .collect();
    let (mut preferred, others): (Vec<Algorithm>, Vec<Algorithm>) = HOST_KEY_ALGORITHMS
        .iter()
        .cloned()
        .partition(|algorithm| known_types.contains(&algorithm_key_type(algorithm)));
    preferred.extend(others);
    preferred
}

fn algorithm_key_type(algorithm: &Algorithm) -> KeyType {
    match algorithm {
        Algorithm::Ed25519 => KeyType::Ed25519,
        Algorithm::Ecdsa {
            curve: EcdsaCurve::NistP256,
        } => KeyType::Ecdsa256,
        Algorithm::Ecdsa {
            curve: EcdsaCurve::NistP384,
        } => KeyType::Ecdsa384,
        Algorithm::Ecdsa {
            curve: EcdsaCurve::NistP521,
        } => KeyType::Ecdsa521,
        Algorithm::Rsa { .. } => KeyType::Rsa,
        _ => KeyType::Unknown,
    }
}

/// One attempt to connect and sign in, in sshj's order: the address, the
/// socket, the key exchange with the host key check, then the key file and
/// the login.
struct Attempt {
    address: String,
    port: i32,
    login: SshLogin,
    algorithms: Vec<Algorithm>,
    checker: Checker,
}

impl Attempt {
    async fn run(self) -> std::result::Result<Handle<Checker>, String> {
        let Attempt {
            address,
            port,
            login,
            algorithms,
            checker,
        } = self;
        let seen = checker.seen.clone();
        let stream = open_socket(&address, port).await?;
        let config = Arc::new(client::Config {
            preferred: russh::Preferred {
                key: Cow::Owned(algorithms),
                ..russh::Preferred::DEFAULT
            },
            keepalive_interval: Some(KEEPALIVE_INTERVAL),
            keepalive_max: KEEPALIVE_MAX,
            ..Default::default()
        });
        let mut handle = match client::connect_stream(config, stream, checker).await {
            Ok(handle) => handle,
            Err(error) => {
                let seen = lock(&seen);
                if let Some(failure) = &seen.failure {
                    return Err(failure.clone());
                }
                if let (true, Some(key)) = (seen.refused, &seen.key) {
                    return Err(format!(
                        "Could not verify `{}` host key with fingerprint `{}` for `{address}` on port {port}",
                        KeyType::of(key).name(),
                        md5_fingerprint(key),
                    ));
                }
                return Err(error.to_string());
            }
        };
        let signed_in = sign_in(&mut handle, &login).await;
        match signed_in {
            Ok(()) => Ok(handle),
            Err(message) => {
                let _ = handle.disconnect(Disconnect::ByApplication, "", "en").await;
                Err(message)
            }
        }
    }
}

/// The address resolved as the JVM resolves it (IPv4 first), then a socket to
/// the first address within sshj's timeout, worded as the JVM words failures.
async fn open_socket(
    address: &str,
    port: i32,
) -> std::result::Result<tokio::net::TcpStream, String> {
    let port = u16::try_from(port).map_err(|_| format!("port out of range:{port}"))?;
    let resolved: Vec<SocketAddr> = match tokio::net::lookup_host((address, port)).await {
        Ok(found) => found.collect(),
        Err(_) => return Err(address.to_string()),
    };
    let Some(target) = resolved
        .iter()
        .find(|it| it.is_ipv4())
        .or_else(|| resolved.first())
        .copied()
    else {
        return Err(address.to_string());
    };
    match tokio::time::timeout(CONNECT_TIMEOUT, tokio::net::TcpStream::connect(target)).await {
        Err(_) => Err("Connect timed out".to_string()),
        Ok(Err(error)) => Err(format!("{} (connect failed)", os_reason(&error))),
        Ok(Ok(stream)) => Ok(stream),
    }
}

async fn sign_in(
    handle: &mut Handle<Checker>,
    login: &SshLogin,
) -> std::result::Result<(), String> {
    match login {
        SshLogin::Password { user, password } => {
            let result = handle
                .authenticate_password(user.as_str(), password.as_str())
                .await
                .map_err(|error| error.to_string())?;
            match result {
                AuthResult::Success => Ok(()),
                AuthResult::Failure { .. } => Err(EXHAUSTED.to_string()),
            }
        }
        SshLogin::Key {
            user,
            key,
            passphrase,
        } => {
            let key = private_key(key, passphrase.as_deref())?;
            sign_in_with_key(handle, user, key).await
        }
        SshLogin::KeyFile {
            user,
            path,
            passphrase,
        } => {
            let bytes = std::fs::read(path)
                .map_err(|error| java_io_message(std::path::Path::new(&java_path(path)), &error))?;
            let key = private_key(&kt::string_from_utf8(&bytes), passphrase.as_deref())?;
            sign_in_with_key(handle, user, key).await
        }
    }
}

/// The key in `text`, as sshj finds it: a file it can't tell the format of
/// fails at once, while a key it can't decrypt or read fails only as a login
/// the host refused.
fn private_key(
    text: &str,
    passphrase: Option<&str>,
) -> std::result::Result<Option<PrivateKey>, String> {
    let header = text
        .split(['\n', '\r'])
        .map(crate::java::trim)
        .find(|line| !line.is_empty())
        .ok_or_else(|| "Empty file".to_string())?;
    let known = (header.starts_with("-----BEGIN") && header.ends_with("PRIVATE KEY-----"))
        || header.starts_with("PuTTY-User-Key-File-");
    if !known {
        return Err("No provider available for Unknown key file".to_string());
    }
    Ok(russh::keys::decode_secret_key(text, passphrase).ok())
}

async fn sign_in_with_key(
    handle: &mut Handle<Checker>,
    user: &str,
    key: Option<PrivateKey>,
) -> std::result::Result<(), String> {
    let Some(key) = key else {
        return Err(EXHAUSTED.to_string());
    };
    let key = Arc::new(key);
    let hashes: Vec<Option<HashAlg>> = if key.algorithm().is_rsa() {
        match handle.best_supported_rsa_hash().await {
            Ok(Some(best)) => vec![best],
            // A host that doesn't list its signature algorithms: the
            // strongest first.
            _ => vec![Some(HashAlg::Sha512), Some(HashAlg::Sha256), None],
        }
    } else {
        vec![None]
    };
    for hash in hashes {
        let result = handle
            .authenticate_publickey(user, PrivateKeyWithHashAlg::new(key.clone(), hash))
            .await
            .map_err(|error| error.to_string())?;
        if let AuthResult::Success = result {
            return Ok(());
        }
    }
    Err(EXHAUSTED.to_string())
}

/// Runs one command as sshj runs it for the Android `SshHost`: stdout to its
/// end, stderr read and dropped so it can't stall the command, the exit
/// status ignored. When the time is up sshj closes the channel, and the host
/// closes its side only once the command ends: the answer is then what the
/// command printed before its time was up. Only a failure after that reads as
/// taking too long.
///
/// russh forgets a channel it closed and drops the host's close, so the
/// channel stays open here and the time only freezes the output; the host
/// still ends the channel when the command ends.
async fn exec(
    connection: Arc<Connection>,
    name: String,
    command: String,
    timeout_millis: i64,
) -> std::result::Result<Vec<u8>, String> {
    let took_longer = || {
        format!(
            "{name} took longer than {} s to answer",
            timeout_millis / 1000
        )
    };
    let time = Duration::from_millis(u64::try_from(timeout_millis).unwrap_or(0));
    let mut turn = match tokio::time::timeout(time, connection.turn()).await {
        Ok(turn) => Some(turn?),
        Err(_) => return Err(took_longer()),
    };
    let mut channel = connection
        .handle
        .channel_open_session()
        .await
        .map_err(|error| error.to_string())?;
    let deadline = tokio::time::Instant::now() + time;
    let watchdog = tokio::time::sleep_until(deadline);
    tokio::pin!(watchdog);
    let mut timed_out = false;
    channel
        .exec(true, command.into_bytes())
        .await
        .map_err(|error| error.to_string())?;
    let mut output = Vec::new();
    // Stdout to its end. Once the time is up sshj reads on only until the
    // host closes the channel, which it does when the command ends.
    loop {
        tokio::select! {
            message = channel.wait() => match message {
                Some(ChannelMsg::Data { data }) if !timed_out => output.extend_from_slice(&data),
                Some(ChannelMsg::Eof) if !timed_out => break,
                Some(ChannelMsg::Close) => return Ok(output),
                Some(ChannelMsg::Failure) => {
                    let _ = channel.close().await;
                    return Err(if timed_out { took_longer() } else { "Request failed".to_string() });
                }
                Some(_) => {}
                None => return Err(BROKEN.to_string()),
            },
            () = &mut watchdog, if !timed_out => {
                timed_out = true;
                turn = None;
            }
        }
    }
    // Then up to five seconds for the host to close the channel.
    let join = tokio::time::sleep(JOIN_TIMEOUT);
    tokio::pin!(join);
    loop {
        tokio::select! {
            message = channel.wait() => match message {
                Some(ChannelMsg::Close) => return Ok(output),
                Some(_) => {}
                None => return Err(BROKEN.to_string()),
            },
            () = &mut watchdog, if !timed_out => {
                timed_out = true;
                turn = None;
            }
            () = &mut join => break,
        }
    }
    // The answer is settled: what is left is waiting for the host.
    drop(turn);
    let failure = if timed_out {
        took_longer()
    } else {
        "Timeout expired: 5 SECONDS".to_string()
    };
    // Closing the session then waits for the host's close, up to sshj's
    // connection timeout; the host closes it when the command ends.
    let _ = tokio::time::timeout(CONNECTION_TIMEOUT, async {
        while let Some(message) = channel.wait().await {
            if matches!(message, ChannelMsg::Close) {
                break;
            }
        }
    })
    .await;
    let _ = channel.close().await;
    Err(failure)
}

/// A file's attributes as the server's files need them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attributes {
    pub size: u64,
    /// Seconds since 1970; 0 when the server didn't say, as with sshj.
    pub mtime: u32,
    pub is_dir: bool,
}

impl Attributes {
    fn of(attributes: &FileAttributes) -> Attributes {
        Attributes {
            size: attributes.size.unwrap_or(0),
            mtime: attributes.mtime.unwrap_or(0),
            is_dir: attributes.is_dir(),
        }
    }
}

/// An SFTP session on the connection, with the operations the server uses,
/// worded as sshj words their failures: a status from the host is its own
/// message.
pub struct Sftp {
    session: Arc<SftpSession>,
    _turn: OwnedSemaphorePermit,
}

type SftpResult<T> = std::result::Result<T, russh_sftp::client::error::Error>;

fn sftp_error(error: russh_sftp::client::error::Error) -> AgentError {
    match error {
        russh_sftp::client::error::Error::Status(status) => AgentError::io(status.error_message),
        // A failed read or write comes back through std's I/O error, holding
        // the host's words.
        russh_sftp::client::error::Error::IO(message) => AgentError::io(message),
        other => AgentError::io(other.to_string()),
    }
}

impl Sftp {
    fn open(connection: &Arc<Connection>) -> Result<Sftp> {
        let connection = connection.clone();
        let (session, turn) = on_io(async move {
            let wait = Duration::from_secs(SFTP_TIMEOUT_SECONDS);
            let turn = tokio::time::timeout(wait, connection.turn())
                .await
                .map_err(|_| format!("Timeout expired: {SFTP_TIMEOUT_SECONDS} SECONDS"))
                .and_then(|turn| turn)
                .map_err(AgentError::io)?;
            let channel = connection
                .handle
                .channel_open_session()
                .await
                .map_err(|error| AgentError::io(error.to_string()))?;
            channel
                .request_subsystem(true, "sftp")
                .await
                .map_err(|error| AgentError::io(error.to_string()))?;
            let session = SftpSession::new(channel.into_stream())
                .await
                .map_err(sftp_error)?;
            session.set_timeout(SFTP_TIMEOUT_SECONDS);
            Ok::<_, AgentError>((session, turn))
        })
        .ok_or_else(stopped)??;
        Ok(Sftp {
            session: Arc::new(session),
            _turn: turn,
        })
    }

    fn close(&self) {
        let session = self.session.clone();
        let _ = on_io(async move { session.close().await });
    }

    fn run<T: Send + 'static, F>(&self, work: impl FnOnce(Arc<SftpSession>) -> F) -> Result<T>
    where
        F: Future<Output = SftpResult<T>> + Send + 'static,
    {
        on_io(work(self.session.clone()))
            .ok_or_else(stopped)?
            .map_err(sftp_error)
    }

    /// The file's attributes; none when nothing is there. Other failures stay
    /// failures.
    pub fn stat_existence(&self, path: &str) -> Result<Option<Attributes>> {
        let path = path.to_string();
        let found = on_io({
            let session = self.session.clone();
            async move { session.metadata(path).await }
        })
        .ok_or_else(stopped)?;
        match found {
            Ok(attributes) => Ok(Some(Attributes::of(&attributes))),
            Err(russh_sftp::client::error::Error::Status(status))
                if status.status_code == StatusCode::NoSuchFile =>
            {
                Ok(None)
            }
            Err(error) => Err(sftp_error(error)),
        }
    }

    /// The link's own attributes, not those of what it points to.
    pub fn lstat(&self, path: &str) -> Result<Attributes> {
        let path = path.to_string();
        self.run(|session| async move { session.symlink_metadata(path).await })
            .map(|attributes| Attributes::of(&attributes))
    }

    pub fn canonicalize(&self, path: &str) -> Result<String> {
        let path = path.to_string();
        self.run(|session| async move { session.canonicalize(path).await })
            .map(|path| path.to_string())
    }

    /// The file's bytes, read in chunks; none once more than `limit` bytes
    /// have come, so a file that grew past it is not read on.
    pub fn read_capped(&self, path: &str, limit: u64) -> Result<Option<Vec<u8>>> {
        let path = path.to_string();
        self.run(|session| async move {
            let mut file = session.open_with_flags(path, OpenFlags::READ).await?;
            let mut out = Vec::new();
            let mut buffer = vec![0u8; CHUNK];
            loop {
                let read = file.read(&mut buffer).await?;
                if read == 0 {
                    break;
                }
                out.extend_from_slice(&buffer[..read]);
                if out.len() as u64 > limit {
                    let _ = file.shutdown().await;
                    return Ok(None);
                }
            }
            let _ = file.shutdown().await;
            Ok(Some(out))
        })
    }

    /// Writes `bytes` over the file at `path`, or makes it; a file that is
    /// there keeps its permissions.
    pub fn write(&self, path: &str, bytes: &[u8]) -> Result<()> {
        let flags = OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::TRUNCATE;
        self.write_with(path, bytes, flags, FileAttributes::empty())
    }

    /// Creates `path` with `mode` permissions and writes `bytes`; fails if it
    /// is already there.
    pub fn create_new(&self, path: &str, bytes: &[u8], mode: u32) -> Result<()> {
        let flags = OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE;
        let mut attributes = FileAttributes::empty();
        attributes.permissions = Some(mode);
        self.write_with(path, bytes, flags, attributes)
    }

    fn write_with(
        &self,
        path: &str,
        bytes: &[u8],
        flags: OpenFlags,
        attributes: FileAttributes,
    ) -> Result<()> {
        let path = path.to_string();
        let bytes = bytes.to_vec();
        self.run(|session| async move {
            let mut file = session
                .open_with_flags_and_attributes(path, flags, attributes)
                .await?;
            for chunk in bytes.chunks(CHUNK) {
                file.write_all(chunk).await?;
            }
            file.shutdown().await?;
            Ok(())
        })
    }

    pub fn mkdir(&self, path: &str) -> Result<()> {
        let path = path.to_string();
        self.run(|session| async move { session.create_dir(path).await })
    }

    /// Makes `path` and the folders above it that are not there yet, as
    /// sshj's `mkdirs` walks up to the first folder that is.
    pub fn mkdirs(&self, path: &str) -> Result<()> {
        let mut missing: Vec<String> = Vec::new();
        let mut current = self.components(path)?;
        loop {
            match self.stat_existence(&current.path)? {
                None => missing.push(current.path.clone()),
                Some(attributes) if !attributes.is_dir => {
                    return Err(AgentError::io(format!(
                        "{} exists but is not a directory",
                        current.path
                    )));
                }
                Some(_) => break,
            }
            current = self.components(&current.parent)?;
        }
        while let Some(folder) = missing.pop() {
            self.mkdir(&folder)?;
        }
        Ok(())
    }

    /// sshj's `PathHelper.getComponents`.
    fn components(&self, path: &str) -> Result<PathComponents> {
        if path == "/" {
            return Ok(PathComponents::new("", "/"));
        }
        if path.is_empty() || path == "." || path == "./" {
            let home = self.canonicalize(".")?;
            return self.components(&home);
        }
        let without = path.strip_suffix('/').unwrap_or(path);
        let (parent, name) = match without.rfind('/') {
            None => ("", without),
            Some(0) => ("/", &without[1..]),
            Some(at) => (&without[..at], &without[at + 1..]),
        };
        if name == "." || name == ".." {
            let canonical = self.canonicalize(path)?;
            return Ok(PathComponents::of(&canonical));
        }
        Ok(PathComponents::new(parent, name))
    }

    pub fn rename(&self, from: &str, to: &str) -> Result<()> {
        let (from, to) = (from.to_string(), to.to_string());
        self.run(|session| async move { session.rename(from, to).await })
    }

    pub fn rm(&self, path: &str) -> Result<()> {
        let path = path.to_string();
        self.run(|session| async move { session.remove_file(path).await })
    }

    pub fn rmdir(&self, path: &str) -> Result<()> {
        let path = path.to_string();
        self.run(|session| async move { session.remove_dir(path).await })
    }

    /// The names in a folder, as the host lists them.
    pub fn ls(&self, path: &str) -> Result<Vec<String>> {
        let path = path.to_string();
        self.run(|session| async move {
            let entries = session.read_dir(path).await?;
            Ok(entries.map(|entry| entry.file_name()).collect())
        })
    }
}

/// sshj's `PathComponents`: a parent and a name, and the path they make.
struct PathComponents {
    parent: String,
    path: String,
}

impl PathComponents {
    fn new(parent: &str, name: &str) -> PathComponents {
        let adjusted = if name.starts_with('/') {
            name.to_string()
        } else if parent.ends_with('/') {
            format!("{parent}{name}")
        } else if parent.is_empty() {
            name.to_string()
        } else {
            format!("{parent}/{name}")
        };
        let path = if adjusted != "/" {
            adjusted
                .strip_suffix('/')
                .map(str::to_string)
                .unwrap_or(adjusted)
        } else {
            adjusted
        };
        PathComponents {
            parent: parent.to_string(),
            path,
        }
    }

    /// Components of a path the host already made canonical.
    fn of(path: &str) -> PathComponents {
        if path == "/" {
            return PathComponents::new("", "/");
        }
        let without = path.strip_suffix('/').unwrap_or(path);
        match without.rfind('/') {
            None => PathComponents::new("", without),
            Some(0) => PathComponents::new("/", &without[1..]),
            Some(at) => PathComponents::new(&without[..at], &without[at + 1..]),
        }
    }
}

/// The few file operations an attachment upload needs, over SFTP.
struct Files<'a>(&'a Sftp);

impl AgentHostFiles for Files<'_> {
    fn exists(&self, path: &str) -> Result<bool> {
        Ok(self.0.stat_existence(path)?.is_some())
    }

    fn home_directory(&self) -> Result<String> {
        Ok(self
            .0
            .canonicalize(".")
            .ok()
            .filter(|home| !home.is_empty())
            .unwrap_or_else(|| "/".to_string()))
    }

    fn create_new(&self, path: &str, bytes: &[u8], mode: u32) -> Result<()> {
        self.0.create_new(path, bytes, mode)
    }

    fn remove(&self, path: &str) -> Result<()> {
        self.0.rm(path)
    }
}
