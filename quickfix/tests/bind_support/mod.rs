//! An acceptor bound to one address with `SocketAcceptHost` (KRX fork; gateway review B6), or
//! whose session lists the addresses it may log on from (`AllowedRemoteAddresses`), shared by the
//! `acceptor_bind` and `allowed_addresses` cucumber suites.

use std::io::{ErrorKind, Read};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use quickfix::{dictionary_item::*, *};

/// QuickFIX keeps its sessions in one process-wide registry: one engine pair at a time.
pub static ENGINE_LOCK: Mutex<()> = Mutex::new(());

/// The application of every engine here: it does nothing.
struct Quiet;
impl ApplicationCallback for Quiet {}

static QUIET: Quiet = Quiet;
static NO_LOG: NullLogger = NullLogger;

/// Builds an engine from plain data `D` and the parts it borrows.
type Build<D> = for<'a> fn(
    &D,
    &'a Application<'static, Quiet>,
    &'a MemoryMessageStoreFactory,
    &'a LogFactory<'static, NullLogger>,
) -> Result<Box<dyn ConnectionHandler + 'a>, QuickFixError>;

/// An engine (acceptor or initiator) on its own thread, which owns everything the engine borrows
/// (no leak, and QuickFIX's handles need not be `Send`). Dropping it stops the engine.
#[derive(Debug)]
pub struct Engine {
    stop: Option<mpsc::Sender<()>>,
    logged_on: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    /// Whether the engine has a session logged on.
    pub fn is_logged_on(&self) -> bool {
        self.logged_on.load(Ordering::SeqCst)
    }

    /// Builds and starts the engine on a new thread; returns once `start()` returned.
    fn spawn<D: Send + 'static>(data: D, build: Build<D>) -> Result<Self, QuickFixError> {
        let (started_tx, started_rx) = mpsc::channel();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let logged_on = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&logged_on);
        let thread = thread::spawn(move || {
            let result = run(&data, build, &started_tx, &stop_rx, &flag);
            if let Err(error) = result {
                let _ = started_tx.send(Err(error));
            }
        });
        let engine = Self {
            stop: Some(stop_tx),
            logged_on,
            thread: Some(thread),
        };
        let started = started_rx
            .recv()
            .unwrap_or_else(|_| Err(QuickFixError::InvalidArgument("engine thread ended".into())));
        started.map(|()| engine)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The engine thread: build, start, report, keep `logged_on` current until told to stop.
fn run<D>(
    data: &D,
    build: Build<D>,
    started: &mpsc::Sender<Result<(), QuickFixError>>,
    stop: &mpsc::Receiver<()>,
    logged_on: &AtomicBool,
) -> Result<(), QuickFixError> {
    let application = Application::try_new(&QUIET)?;
    let store = MemoryMessageStoreFactory::new();
    let log = LogFactory::try_new(&NO_LOG)?;
    let mut engine = build(data, &application, &store, &log)?;
    engine.start()?;
    let _ = started.send(Ok(()));
    while let Err(mpsc::RecvTimeoutError::Timeout) = stop.recv_timeout(Duration::from_millis(20)) {
        logged_on.store(engine.is_logged_on().unwrap_or(false), Ordering::SeqCst);
    }
    engine.stop()
}

/// A port nothing listens on now.
pub fn free_port() -> u16 {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .and_then(|listener| listener.local_addr())
        .map(|address| address.port())
        .expect("an ephemeral port")
}

fn session_items(port: u16) -> Result<Dictionary, QuickFixError> {
    Dictionary::try_from_items(&[
        &StartTime("00:00:00"),
        &EndTime("23:59:59"),
        &HeartBtInt(20),
        &DataDictionary("../quickfix-ffi/libquickfix/spec/FIX44.xml"),
        &SocketAcceptPort(port),
        &SocketConnectPort(port),
    ])
}

/// Starts a gateway (a threaded acceptor, the kind the gateway runs) with one session per
/// `(broker, host)` on `port`, each bound to its host.
///
/// # Errors
///
/// What QuickFIX refuses while building or starting the acceptor.
pub fn start_gateway(port: u16, sessions: &[(&str, &str)]) -> Result<Engine, QuickFixError> {
    let sessions = sessions
        .iter()
        .map(|(broker, host)| GatewaySession {
            broker: (*broker).to_owned(),
            host: Some((*host).to_owned()),
            ..GatewaySession::default()
        })
        .collect();
    gateway(port, sessions)
}

/// Starts a gateway with one session for `broker` on `port`, whose port caps its connections
/// (`SocketAcceptMaxConnections`) and gives a new connection seconds to log on
/// (`SocketAcceptLogonTimeout`), each when set (KRX fork, V1 16; S-5).
///
/// # Errors
///
/// What QuickFIX refuses while building or starting the acceptor.
pub fn start_gateway_limited(
    port: u16,
    broker: &str,
    max_connections: Option<u32>,
    logon_timeout: Option<u32>,
) -> Result<Engine, QuickFixError> {
    gateway(
        port,
        vec![GatewaySession {
            broker: broker.to_owned(),
            max_connections,
            logon_timeout,
            ..GatewaySession::default()
        }],
    )
}

/// Starts a gateway with one session for `broker` on `port`, which may log on only from the
/// addresses in `allowed` (`AllowedRemoteAddresses`; gateway review B6 follow-up).
///
/// # Errors
///
/// What QuickFIX refuses while building or starting the acceptor.
pub fn start_gateway_allowing(
    port: u16,
    broker: &str,
    allowed: &str,
) -> Result<Engine, QuickFixError> {
    gateway(
        port,
        vec![GatewaySession {
            broker: broker.to_owned(),
            allowed: Some(allowed.to_owned()),
            ..GatewaySession::default()
        }],
    )
}

/// A gateway session: its broker, and its port's settings, each when set.
#[derive(Debug, Default)]
struct GatewaySession {
    broker: String,
    /// `SocketAcceptHost`
    host: Option<String>,
    /// `AllowedRemoteAddresses`
    allowed: Option<String>,
    /// `SocketAcceptMaxConnections`
    max_connections: Option<u32>,
    /// `SocketAcceptLogonTimeout`
    logon_timeout: Option<u32>,
}

fn gateway(port: u16, sessions: Vec<GatewaySession>) -> Result<Engine, QuickFixError> {
    Engine::spawn(
        (port, sessions),
        |(port, sessions), application, store, log| {
            let mut settings = SessionSettings::new();
            settings.set(
                None,
                Dictionary::try_from_items(&[&ConnectionType::Acceptor])?,
            )?;
            for session in sessions {
                let mut items = session_items(*port)?;
                if let Some(host) = &session.host {
                    SocketAcceptHost(host).apply_param(&mut items)?;
                }
                if let Some(allowed) = &session.allowed {
                    AllowedRemoteAddresses(allowed).apply_param(&mut items)?;
                }
                if let Some(cap) = session.max_connections {
                    SocketAcceptMaxConnections(cap).apply_param(&mut items)?;
                }
                if let Some(seconds) = session.logon_timeout {
                    SocketAcceptLogonTimeout(seconds).apply_param(&mut items)?;
                }
                let session = SessionId::try_new("FIX.4.4", "GATEWAY", &session.broker, "")?;
                settings.set(Some(&session), items)?;
            }
            let acceptor = Acceptor::try_new(
                &settings,
                application,
                store,
                log,
                FixSocketServerKind::MultiThreaded,
            )?;
            Ok(Box::new(acceptor))
        },
    )
}

/// Starts the broker `name` (a threaded initiator), connecting to `address:port`.
///
/// # Errors
///
/// What QuickFIX refuses while building or starting the initiator.
pub fn start_broker(name: &str, address: &str, port: u16) -> Result<Engine, QuickFixError> {
    let data = (name.to_owned(), address.to_owned(), port);
    Engine::spawn(data, |(name, address, port), application, store, log| {
        let mut settings = SessionSettings::new();
        settings.set(
            None,
            Dictionary::try_from_items(&[&ConnectionType::Initiator, &ReconnectInterval(1)])?,
        )?;
        let mut items = session_items(*port)?;
        SocketConnectHost(address).apply_param(&mut items)?;
        let session = SessionId::try_new("FIX.4.4", name, "GATEWAY", "")?;
        settings.set(Some(&session), items)?;
        let initiator = Initiator::try_new(
            &settings,
            application,
            store,
            log,
            FixSocketServerKind::MultiThreaded,
        )?;
        Ok(Box::new(initiator))
    })
}

/// Polls `done` every 20 ms until it holds or `timeout` passes; returns its last answer.
pub fn wait_until(timeout: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while !done() {
        if start.elapsed() > timeout {
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
    true
}

/// An IPv4 address of this host other than 127.0.0.1, or `None` when it has none.
///
/// The source address the kernel picks for a route out (a UDP `connect` sends nothing; 192.0.2.1
/// is TEST-NET-1); failing that, on Linux, 127.0.0.2, which is local there (macOS answers only
/// 127.0.0.1 unless aliased).
pub fn other_local_address() -> Option<Ipv4Addr> {
    let routed = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .and_then(|socket| {
            socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9))?;
            socket.local_addr()
        })
        .ok()
        .and_then(|address| match address {
            SocketAddr::V4(v4) if !v4.ip().is_loopback() && !v4.ip().is_unspecified() => {
                Some(*v4.ip())
            }
            _ => None,
        });
    if routed.is_some() || !cfg!(target_os = "linux") {
        return routed;
    }
    Some(Ipv4Addr::new(127, 0, 0, 2))
}

/// Whether the gateway closes `stream`, which sends nothing, within `timeout`.
pub fn closed_within(stream: &mut TcpStream, timeout: Duration) -> bool {
    let start = Instant::now();
    let mut buffer = [0_u8; 256];
    while start.elapsed() < timeout {
        if stream
            .set_read_timeout(Some(Duration::from_millis(100)))
            .is_err()
        {
            return true;
        }
        match stream.read(&mut buffer) {
            Ok(0) => return true,
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::WouldBlock => {}
            Err(error) if error.kind() == ErrorKind::TimedOut => {}
            Err(_) => return true,
        }
    }
    false
}

/// Whether a TCP connection to `address:port` is accepted within a second.
pub fn connects(address: Ipv4Addr, port: u16) -> bool {
    TcpStream::connect_timeout(&SocketAddr::from((address, port)), Duration::from_secs(1)).is_ok()
}
