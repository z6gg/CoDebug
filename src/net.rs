//! The private link between the two apps. iroh finds the best path by itself:
//! straight over the internet, over Radmin VPN, Tailscale or the local network
//! when both have it, and through an encrypted https relay when nothing direct
//! works (common behind Egyptian carrier NAT).

use std::collections::VecDeque;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use data_encoding::BASE64URL_NOPAD;
use iroh::endpoint::{Connection, RecvStream, SendStream, presets};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayMode, RelayUrl, SecretKey, TransportAddr};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::timeout;

use crate::agent::Access;
use crate::core::{Mood, Talk};
use crate::remote::Act;

const alpn: &[u8] = b"codebug/1";
const version: u16 = 2;
const max_frame: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy)]
pub struct Opts {
    pub relay: bool,
    pub direct: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Self { relay: true, direct: true }
    }
}

#[derive(Clone)]
pub struct Me {
    pub name: String,
    pub agent: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Body {
    Agent {
        text: String,
        end: bool,
    },
    Human(String),
    State {
        mood: Mood,
        note: String,
    },
    Bye,
    // the rest is for one agent working on the other PC
    Want {
        id: u64,
        why: String,
        act: Act,
    },
    Got {
        id: u64,
        ok: bool,
        text: String,
    },
    Part {
        id: u64,
        text: String,
    },
    /// stop everything that is still going
    Halt,
    /// for the agent, from the person at that PC
    Say(String),
    Note(String),
    Rules {
        access: Option<Access>,
        talk: Option<Talk>,
    },
}

#[derive(Debug)]
pub enum Ev {
    Code { code: String, relay: bool },
    Up { name: String, agent: String, task: String },
    Msg(Body),
    Path { label: String, ms: u32 },
    Down,
    Over,
    Fail(String),
}

/// Dropping the Link says goodbye and closes the connection.
pub struct Link {
    tx: UnboundedSender<Body>,
}

impl Link {
    pub fn send(&self, b: Body) {
        let _ = self.tx.send(b);
    }
}

#[derive(Serialize, Deserialize)]
struct Invite {
    id: [u8; 32],
    key: [u8; 16],
    relay: Option<String>,
    addrs: Vec<SocketAddr>,
}

/// What a code is for, as far as it says so itself.
#[derive(Clone, PartialEq, Debug)]
pub enum Code {
    Pair,
    /// someone's agent wants to work on this PC
    Help(String),
}

impl Invite {
    fn encode(&self, help: Option<&str>) -> String {
        let raw = |v: Result<Vec<u8>, _>| BASE64URL_NOPAD.encode(&v.unwrap_or_default());
        match help {
            Some(name) => format!("cdr1-{}", raw(postcard::to_allocvec(&(self, name)))),
            None => format!("cd1-{}", raw(postcard::to_allocvec(self))),
        }
    }

    fn parse(s: &str) -> Option<(Self, Code)> {
        // chat apps like to add line breaks and quotes
        let s: String = s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
        let raw = |s: &str| BASE64URL_NOPAD.decode(s.as_bytes()).ok();
        if let Some(s) = s.strip_prefix("cdr1-") {
            let (i, name): (Self, String) = postcard::from_bytes(&raw(s)?).ok()?;
            return Some((i, Code::Help(name.chars().filter(|c| !c.is_control()).take(40).collect())));
        }
        Some((postcard::from_bytes(&raw(s.strip_prefix("cd1-")?)?).ok()?, Code::Pair))
    }

    fn addr(&self) -> Option<EndpointAddr> {
        let mut a = EndpointAddr::new(EndpointId::from_bytes(&self.id).ok()?);
        if let Some(r) = self.relay.as_ref().and_then(|r| r.parse::<RelayUrl>().ok()) {
            a = a.with_relay_url(r);
        }
        for i in &self.addrs {
            a = a.with_ip_addr(*i);
        }
        Some(a)
    }
}

pub fn read(code: &str) -> Option<Code> {
    Invite::parse(code).map(|c| c.1)
}

#[derive(Serialize, Deserialize)]
struct Hello {
    v: u16,
    key: [u8; 16],
    name: String,
    agent: String,
    seen: u64,
}

#[derive(Serialize, Deserialize)]
enum Welcome {
    Yes { name: String, agent: String, task: String, seen: u64 },
    No(String),
}

#[derive(Serialize, Deserialize)]
struct Frame {
    seq: u64,
    ack: u64,
    body: Option<Body>,
}

/// Survives reconnects, so nothing said while the line was down is lost.
#[derive(Default)]
struct Carry {
    last: u64,
    seen: u64,
    sent: VecDeque<(u64, Body)>,
}

impl Carry {
    fn frame(&mut self, b: Body) -> Frame {
        if matches!(b, Body::State { .. } | Body::Part { .. } | Body::Bye) {
            return Frame { seq: 0, ack: self.seen, body: Some(b) };
        }
        self.last += 1;
        self.sent.push_back((self.last, b.clone()));
        Frame { seq: self.last, ack: self.seen, body: Some(b) }
    }

    fn acked(&mut self, n: u64) {
        self.sent.retain(|(s, _)| *s > n);
    }

    /// True when the frame is new and should be handled.
    fn take(&mut self, f: &Frame) -> bool {
        self.acked(f.ack);
        if f.seq == 0 {
            return true;
        }
        let new = f.seq > self.seen;
        self.seen = self.seen.max(f.seq);
        new
    }
}

async fn put<T: Serialize>(s: &mut SendStream, v: &T) -> Result<(), String> {
    let b = serde_json::to_vec(v).map_err(|e| e.to_string())?;
    s.write_all(&(b.len() as u32).to_be_bytes()).await.map_err(|e| e.to_string())?;
    s.write_all(&b).await.map_err(|e| e.to_string())
}

async fn get<T: DeserializeOwned>(r: &mut RecvStream) -> Result<T, String> {
    let mut n = [0u8; 4];
    r.read_exact(&mut n).await.map_err(|e| e.to_string())?;
    let n = u32::from_be_bytes(n) as usize;
    if n > max_frame {
        return Err("message too large".into());
    }
    let mut b = vec![0u8; n];
    r.read_exact(&mut b).await.map_err(|e| e.to_string())?;
    serde_json::from_slice(&b).map_err(|e| e.to_string())
}

async fn bind(o: Opts) -> Result<Endpoint, String> {
    let mut b = Endpoint::builder(presets::N0).alpns(vec![alpn.to_vec()]);
    if !o.relay {
        b = b.relay_mode(RelayMode::Disabled);
    }
    if !o.direct {
        b = b.clear_ip_transports();
    }
    b.bind().await.map_err(|e| format!("Could not open a network socket: {e}"))
}

pub fn label(ip: IpAddr) -> &'static str {
    let IpAddr::V4(v) = ip else { return "Direct" };
    match v.octets() {
        [26, ..] => "Radmin VPN",
        [100, b, ..] if (64..128).contains(&b) => "Tailscale",
        _ if v.is_private() || v.is_loopback() => "Local network",
        _ => "Direct",
    }
}

/// The adapters a friend could reach us on, best known ones first.
pub fn ways() -> Vec<(&'static str, Ipv4Addr)> {
    let mut v: Vec<_> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| i.is_oper_up() && !i.is_loopback())
        .filter_map(|i| match i.ip() {
            IpAddr::V4(a) if !a.is_link_local() => Some((label(IpAddr::V4(a)), a)),
            _ => None,
        })
        .collect();
    v.sort();
    v.dedup();
    v
}

/// How long it takes to get through to the public relay, if at all.
pub async fn probe() -> Option<Duration> {
    let t = std::time::Instant::now();
    let ep = bind(Opts::default()).await.ok()?;
    let ok = timeout(Duration::from_secs(12), ep.online()).await.is_ok();
    let took = t.elapsed();
    ep.close().await;
    ok.then_some(took)
}

fn path(c: &Connection) -> Option<Ev> {
    let l = c.paths();
    let p = l.iter().find(|p| p.is_selected())?;
    let name = match p.remote_addr() {
        TransportAddr::Relay(_) => "Relay",
        TransportAddr::Ip(a) => label(a.ip().to_canonical()),
        _ => "Direct",
    };
    Some(Ev::Path { label: name.into(), ms: p.rtt().as_millis() as u32 })
}

#[derive(PartialEq)]
enum Quit {
    Lost,
    Over,
}

async fn pump(
    c: &Connection,
    s: &mut SendStream,
    mut r: RecvStream,
    carry: &mut Carry,
    out: &mut UnboundedReceiver<Body>,
    ev: &UnboundedSender<Ev>,
) -> Quit {
    let ack = carry.seen;
    for (seq, b) in carry.sent.clone() {
        if put(s, &Frame { seq, ack, body: Some(b) }).await.is_err() {
            return Quit::Lost;
        }
    }
    // reads happen in their own task because a half read frame can't be resumed
    let (ftx, mut frames) = unbounded_channel::<Frame>();
    let reader = tokio::spawn(async move {
        while let Ok(f) = get::<Frame>(&mut r).await {
            if ftx.send(f).is_err() {
                break;
            }
        }
    });
    let mut tick = tokio::time::interval(Duration::from_secs(2));
    let mut heard = tokio::time::Instant::now();
    let how = loop {
        let f = tokio::select! {
            f = frames.recv() => {
                let Some(f) = f else { break Quit::Lost };
                heard = tokio::time::Instant::now();
                if carry.take(&f) && let Some(b) = f.body {
                    if matches!(b, Body::Bye) {
                        c.close(0u32.into(), b"bye");
                        break Quit::Over;
                    }
                    let _ = ev.send(Ev::Msg(b));
                }
                continue;
            }
            _ = tick.tick() => {
                // both sides tick, so silence means the line is gone
                if heard.elapsed() > Duration::from_secs(14) {
                    break Quit::Lost;
                }
                if let Some(p) = path(c) {
                    let _ = ev.send(p);
                }
                Frame { seq: 0, ack: carry.seen, body: None }
            }
            b = out.recv() => match b {
                Some(b) => carry.frame(b),
                None => {
                    let _ = put(s, &Frame { seq: 0, ack: carry.seen, body: Some(Body::Bye) }).await;
                    let _ = s.finish();
                    // the other side closes once it has read everything
                    let _ = timeout(Duration::from_secs(2), c.closed()).await;
                    break Quit::Over;
                }
            },
        };
        if put(s, &f).await.is_err() {
            break Quit::Lost;
        }
    };
    reader.abort();
    if how == Quit::Lost {
        c.close(1u32.into(), b"lost");
    }
    how
}

fn start<F>(run: impl FnOnce(UnboundedReceiver<Body>, UnboundedSender<Ev>) -> F, ev: UnboundedSender<Ev>) -> Link
where
    F: Future<Output = Result<(), String>> + Send + 'static,
{
    let (tx, out) = unbounded_channel();
    let f = run(out, ev.clone());
    tokio::spawn(async move {
        let _ = ev.send(match f.await {
            Ok(()) => Ev::Over,
            Err(e) => Ev::Fail(e),
        });
    });
    Link { tx }
}

/// `help` is for a code that lets our agent work on the PC of whoever joins.
pub fn host(me: Me, task: String, help: bool, o: Opts, ev: UnboundedSender<Ev>) -> Link {
    start(move |out, ev| serve(me, task, help, o, out, ev), ev)
}

async fn serve(
    me: Me,
    task: String,
    help: bool,
    o: Opts,
    mut out: UnboundedReceiver<Body>,
    ev: UnboundedSender<Ev>,
) -> Result<(), String> {
    let ep = bind(o).await?;
    let relay = o.relay && timeout(Duration::from_secs(12), ep.online()).await.is_ok();
    let here = ep.addr();
    let mut addrs: Vec<SocketAddr> = vec![];
    if o.direct {
        // iroh may skip VPN adapters, so add every one of them ourselves
        let port = ep.bound_sockets().iter().find(|s| s.is_ipv4()).map(|s| s.port());
        addrs.extend(port.into_iter().flat_map(|p| ways().into_iter().map(move |(_, a)| SocketAddr::from((a, p)))));
        addrs.extend(here.ip_addrs().filter(|a| a.is_ipv4()));
        addrs.sort();
        addrs.dedup();
        addrs.truncate(12);
    }
    let mut key = [0u8; 16];
    key.copy_from_slice(&SecretKey::generate().to_bytes()[..16]);
    let invite = Invite { id: *ep.id().as_bytes(), key, relay: here.relay_urls().next().map(|r| r.to_string()), addrs };
    let _ = ev.send(Ev::Code { code: invite.encode(help.then_some(me.name.as_str())), relay });

    let mut guest: Option<EndpointId> = None;
    let mut carry = Carry::default();
    loop {
        let inc = tokio::select! {
            i = ep.accept() => match i { Some(i) => i, None => return Err("The network socket closed".into()) },
            b = out.recv() => match b {
                Some(b) => { carry.frame(b); continue }
                None => { ep.close().await; return Ok(()) }
            },
        };
        let Ok(Ok(c)) = timeout(Duration::from_secs(20), inc.into_future()).await else { continue };
        let hi = timeout(Duration::from_secs(15), async {
            let (s, mut r) = c.accept_bi().await.map_err(|e| e.to_string())?;
            let h: Hello = get(&mut r).await?;
            Ok::<_, String>((s, r, h))
        });
        let Ok(Ok((mut s, r, h))) = hi.await else { continue };
        let same = h.key.iter().zip(&key).fold(0, |a, (x, y)| a | (x ^ y)) == 0;
        let no = if !same {
            Some("That invite code is not valid any more. Ask for a new one.")
        } else if h.v != version {
            Some("You and your friend have different versions of CoDebug. Update both.")
        } else if guest.is_some_and(|g| g != c.remote_id()) {
            Some("Someone already joined with this code. Ask for a new one.")
        } else {
            None
        };
        if let Some(why) = no {
            let _ = put(&mut s, &Welcome::No(why.into())).await;
            let _ = s.finish();
            let _ = timeout(Duration::from_secs(2), c.closed()).await;
            continue;
        }
        guest = Some(c.remote_id());
        carry.acked(h.seen);
        let yes = Welcome::Yes { name: me.name.clone(), agent: me.agent.clone(), task: task.clone(), seen: carry.seen };
        if put(&mut s, &yes).await.is_err() {
            continue;
        }
        let _ = ev.send(Ev::Up { name: h.name, agent: h.agent, task: task.clone() });
        if pump(&c, &mut s, r, &mut carry, &mut out, &ev).await == Quit::Over {
            ep.close().await;
            return Ok(());
        }
        let _ = ev.send(Ev::Down);
    }
}

pub fn join(me: Me, code: &str, o: Opts, ev: UnboundedSender<Ev>) -> Option<Link> {
    let (i, _) = Invite::parse(code)?;
    let a = i.addr()?;
    Some(start(move |out, ev| visit(me, i.key, a, o, out, ev), ev))
}

async fn visit(
    me: Me,
    key: [u8; 16],
    to: EndpointAddr,
    o: Opts,
    mut out: UnboundedReceiver<Body>,
    ev: UnboundedSender<Ev>,
) -> Result<(), String> {
    let ep = bind(o).await?;
    let mut carry = Carry::default();
    let (mut ever, mut tries) = (false, 0u32);
    loop {
        let hello = Hello { v: version, key, name: me.name.clone(), agent: me.agent.clone(), seen: carry.seen };
        let dial = timeout(Duration::from_secs(25), async {
            let c = ep.connect(to.clone(), alpn).await.map_err(|e| e.to_string())?;
            let (mut s, mut r) = c.open_bi().await.map_err(|e| e.to_string())?;
            put(&mut s, &hello).await?;
            let w: Welcome = get(&mut r).await?;
            Ok::<_, String>((c, s, r, w))
        });
        tokio::pin!(dial);
        let got = loop {
            tokio::select! {
                d = &mut dial => break d,
                b = out.recv() => match b {
                    Some(b) => { carry.frame(b); }
                    None => { ep.close().await; return Ok(()) }
                },
            }
        };
        match got {
            Ok(Ok((c, mut s, r, Welcome::Yes { name, agent, task, seen }))) => {
                (ever, tries) = (true, 0);
                carry.acked(seen);
                let _ = ev.send(Ev::Up { name, agent, task });
                if pump(&c, &mut s, r, &mut carry, &mut out, &ev).await == Quit::Over {
                    ep.close().await;
                    return Ok(());
                }
                let _ = ev.send(Ev::Down);
            }
            Ok(Ok((c, _, _, Welcome::No(why)))) => {
                c.close(0u32.into(), b"no");
                ep.close().await;
                return Err(why);
            }
            _ if !ever && tries >= 2 => {
                ep.close().await;
                return Err("Could not reach your friend's PC. Check that their app still shows the invite. If it does, both join the same Radmin VPN or Tailscale network and use a new code.".into());
            }
            _ => tries += 1,
        }
        tokio::time::sleep(Duration::from_secs(tries.min(5) as u64 + 1)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invite_survives_a_chat_app() {
        let i = Invite {
            id: *SecretKey::generate().public().as_bytes(),
            key: [7; 16],
            relay: Some("https://euc1-1.relay.n0.iroh.link./".into()),
            addrs: vec!["26.1.2.3:4000".parse().unwrap()],
        };
        for (help, kind) in [(None, Code::Pair), (Some("Omar"), Code::Help("Omar".into()))] {
            let c = i.encode(help);
            let messy = format!("\"{}\n{}\" ", &c[..40], &c[40..]);
            let (back, what) = Invite::parse(&messy).unwrap();
            assert_eq!((back.id, back.key, back.addrs.len(), what), (i.id, i.key, 1, kind));
            assert!(back.addr().is_some());
        }
        assert!(["hello", "cd1-abc", "cdr1-abc"].iter().all(|c| read(c).is_none()));
    }

    #[test]
    fn repeats_are_dropped_and_acks_clear() {
        let (mut a, mut b) = (Carry::default(), Carry::default());
        let f = a.frame(Body::Human("hi".into()));
        assert!(b.take(&f) && !b.take(&f));
        assert_eq!(a.sent.len(), 1);
        a.take(&Frame { seq: 0, ack: b.seen, body: None });
        assert!(a.sent.is_empty());
    }

    #[test]
    fn names_the_vpns() {
        assert_eq!(label("26.80.1.2".parse().unwrap()), "Radmin VPN");
        assert_eq!(label("100.71.1.2".parse().unwrap()), "Tailscale");
        assert_eq!(label("192.168.1.2".parse().unwrap()), "Local network");
        assert_eq!(label("41.33.1.2".parse().unwrap()), "Direct");
    }
}
