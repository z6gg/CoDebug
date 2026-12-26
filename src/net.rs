//! The private link between the two apps. iroh finds the best path by itself:
//! straight over the internet, over Radmin VPN, Tailscale or the local network
//! when both have it, and through an encrypted https relay when nothing direct
//! works (common behind Egyptian carrier NAT).

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use data_encoding::BASE64URL_NOPAD;
use iroh::endpoint::{Connection, RecvStream, SendStream, presets};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayMode, RelayUrl, SecretKey, TransportAddr};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::timeout;

use crate::agent::{Access, Model, Tune};
use crate::core::{Mood, Talk};
use crate::gift;
use crate::pals::Card;
use crate::remote::Act;

/// From before the app had its name. Changing it would lock out everyone with an older version.
const alpn: &[u8] = b"codebug/1";
const version: u16 = 3;
const max_frame: usize = 4 * 1024 * 1024;
/// Everyone in a session, the host included.
pub const most: usize = 8;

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
    /// so the others can ask to be friends
    pub card: Option<Card>,
}

/// Someone in the session, as the host sees them. The host is number 0.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Who {
    pub id: u32,
    pub name: String,
    pub agent: String,
    pub up: bool,
    pub mood: Mood,
    pub note: String,
    pub card: Option<Card>,
    /// can be given files, since 2.2
    #[serde(default)]
    pub files: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Body {
    Agent {
        text: String,
        end: bool,
        /// whose agents go on, everyone else's just hears it
        to: Vec<u32>,
    },
    Human(String),
    State {
        mood: Mood,
        note: String,
    },
    Bye,
    /// everyone who is here, and which of them you are
    Room {
        you: u32,
        all: Vec<Who>,
    },
    /// from someone else in the session, passed on by the host
    From(u32, Box<Body>),
    /// what was said before you came: who and what
    Past(Vec<(String, String)>),
    // the rest is for one agent working on the other PCs
    Want {
        id: u64,
        why: String,
        act: Act,
    },
    Got {
        id: u64,
        ok: bool,
        text: String,
        /// what the screen looks like, jpegs in base64
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pics: Vec<String>,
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
        /// the agent may use the screen. Older versions never say so and are never asked to
        #[serde(default)]
        screen: Option<bool>,
        /// said once by everyone who knows what is listed after `Gift`
        #[serde(default)]
        new: Option<bool>,
    },
    /// files for whoever has this number. Only for those who said they know what it is
    Gift(u32, u64, gift::Note),
    // from here on only for those who said they are new enough, see `Rules`
    /// another chat in the same session: its number and what it is about
    Open(u32, String),
    Shut(u32),
    /// something that belongs to that chat
    Chat(u32, Box<Body>),
    /// what the chat turned out to be about
    Title(String),
    /// words with pictures, jpegs in base64, for the agent or for the people
    Show {
        text: String,
        pics: Vec<String>,
        agent: bool,
    },
    /// what the agent can run on and what it runs on now, for a friend who may pick
    Models(Vec<Model>, Tune),
    Tune(Tune),
    /// the next picture of the screen, please. Or no more of them
    Watch(bool),
    Frame(String),
}

#[derive(Debug)]
pub enum Ev {
    Code {
        code: String,
        relay: bool,
    },
    /// someone else came with a code that was already used, the host decides
    Knock {
        id: u32,
        name: String,
        agent: String,
    },
    /// that is us, waiting for the host
    Wait,
    Up {
        id: u32,
        name: String,
        agent: String,
        task: String,
        card: Option<Card>,
        files: bool,
    },
    Msg(u32, Body),
    Path {
        id: u32,
        label: String,
        ms: u32,
    },
    Down(u32),
    /// said goodbye
    Left(u32),
    Over,
    Fail(String),
}

enum Cmd {
    Send(Option<u32>, Body),
    Let(u32, bool),
}

/// Dropping the Link says goodbye and closes the connection.
pub struct Link {
    tx: UnboundedSender<Cmd>,
    pub desk: Arc<Desk>,
}

impl Link {
    pub fn send(&self, to: Option<u32>, b: Body) {
        let _ = self.tx.send(Cmd::Send(to, b));
    }

    /// A line for one of several chats, inside this one. It does not keep this one open.
    pub fn branch(&self, n: u32) -> Self {
        let (tx, mut rx) = unbounded_channel();
        let out = self.tx.downgrade();
        tokio::spawn(async move {
            while let Some(c) = rx.recv().await {
                let Some(out) = out.upgrade() else { break };
                if let Cmd::Send(to, b) = c {
                    let _ = out.send(Cmd::Send(to, Body::Chat(n, Box::new(b))));
                }
            }
        });
        Self { tx, desk: Default::default() }
    }

    /// The answer to a knock.
    pub fn admit(&self, id: u32, yes: bool) {
        let _ = self.tx.send(Cmd::Let(id, yes));
    }
}

/// Where the host makes codes for one certain friend. They work once and need no yes.
#[derive(Default)]
pub struct Desk {
    base: Mutex<Option<(Invite, Option<String>)>>,
    keys: Mutex<HashSet<[u8; 16]>>,
}

impl Desk {
    pub fn invite(&self) -> Option<String> {
        let (base, help) = self.base.lock().unwrap().clone()?;
        let key = fresh();
        self.keys.lock().unwrap().insert(key);
        Some(Invite { key, ..base }.encode(help.as_deref()))
    }

    /// The whole invite, for when the short code can't be looked up.
    pub fn long(&self) -> Option<String> {
        let (base, help) = self.base.lock().unwrap().clone()?;
        Some(base.encode(help.as_deref()))
    }
}

pub fn fresh() -> [u8; 16] {
    let mut key = [0u8; 16];
    key.copy_from_slice(&SecretKey::generate().to_bytes()[..16]);
    key
}

#[derive(Clone, Serialize, Deserialize)]
struct Invite {
    id: [u8; 32],
    key: [u8; 16],
    /// only the part that differs when it is one of the public relays
    relay: String,
    addrs: Vec<([u8; 4], u16)>,
}

/// What a code is for, as far as it says so itself.
#[derive(Clone, PartialEq, Debug)]
pub enum Code {
    Pair,
    /// someone's agent wants to work on this PC
    Help(String),
    /// adds a friend, it is not for a session
    Friend,
    /// made by an older Duobug
    Old,
}

/// What people pass on is only a word. The PC that made it opens a door on the network that can be
/// found with nothing but that word, and hands out the real invite there.
const door: &[u8] = b"duobug/door/1";
/// No I, L, O and U, they are too easy to mix up.
const letters: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
pub type Word = [u8; 9];

/// Nine letters out of random bytes.
pub fn pick(raw: &[u8; 32]) -> Word {
    std::array::from_fn(|i| letters[raw[i] as usize % 32])
}

/// Nine letters as people type them, without the word in front.
pub fn typed(s: &str) -> Option<Word> {
    let same = |b| match b {
        b'O' => b'0',
        b'I' | b'L' => b'1',
        b'U' => b'V',
        b => b,
    };
    s.bytes().map(same).collect::<Vec<_>>().try_into().ok()
}

/// Only what counts in a short code.
pub fn plain(s: &str) -> String {
    s.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_uppercase()).collect()
}

/// Slow on purpose, so nobody can go through all the words.
pub fn slow(what: &str, from: &[u8]) -> [u8; 32] {
    let mut k = blake3::derive_key(what, from);
    for _ in 0..1 << 18 {
        k = *blake3::hash(&k).as_bytes();
    }
    k
}

fn spell(w: &Word, help: bool) -> String {
    let s = String::from_utf8_lossy(w);
    format!("{}-{}-{}", if help { "REMOTE" } else { "DUOBUG" }, &s[..5], &s[5..])
}

/// The word in a short code, and whether it lets an agent in.
fn short(s: &str) -> Option<(Word, bool)> {
    let s = plain(s);
    let (rest, help) = match s.strip_prefix("DUOBUG") {
        Some(r) => (r, false),
        None => (s.strip_prefix("REMOTE")?, true),
    };
    Some((typed(rest)?, help))
}

/// The key of the door.
fn cut(w: &Word) -> SecretKey {
    SecretKey::from_bytes(&slow("duobug invite door 1", w))
}

async fn open() -> Option<(Word, Endpoint)> {
    let w = pick(&SecretKey::generate().to_bytes());
    let key = tokio::task::spawn_blocking(move || cut(&w)).await.ok()?;
    let ep = Endpoint::builder(presets::N0).secret_key(key).alpns(vec![door.to_vec()]).bind().await.ok()?;
    timeout(Duration::from_secs(12), ep.online()).await.ok()?;
    Some((w, ep))
}

/// Gives the invite to everyone who finds the door.
async fn hand(ep: Endpoint, long: String) {
    while let Some(i) = ep.accept().await {
        let long = long.clone();
        tokio::spawn(async move {
            let Ok(Ok(c)) = timeout(Duration::from_secs(20), i.into_future()).await else { return };
            let Ok(mut s) = c.open_uni().await else { return };
            let _ = put(&mut s, &long).await;
            let _ = s.finish();
            let _ = timeout(Duration::from_secs(10), c.closed()).await;
        });
    }
}

/// The whole invite behind a short code.
pub async fn find(code: &str, o: Opts) -> Result<String, String> {
    let (w, help) = short(code).ok_or("That is not a Duobug invite code.")?;
    let to = tokio::task::spawn_blocking(move || cut(&w).public()).await.map_err(|e| e.to_string())?;
    let ep = bind(o).await?;
    let mut got = None;
    for n in 0..3 {
        if n > 0 {
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        let ask = timeout(Duration::from_secs(15), async {
            let c = ep.connect(EndpointAddr::new(to), door).await.map_err(|e| e.to_string())?;
            let mut r = c.accept_uni().await.map_err(|e| e.to_string())?;
            get::<String>(&mut r).await
        });
        if let Ok(Ok(s)) = ask.await {
            // it has to be for what the short code said
            got = Invite::parse(&s).filter(|i| matches!(i.1, Code::Help(_)) == help).map(|_| s);
            break;
        }
    }
    ep.close().await;
    got.ok_or("Nobody is waiting with this code. Check the letters, or ask your friend for a new one. They can also send you the long code.".into())
}

const near: (&str, &str) = ("https://", ".relay.n0.iroh.link./");

impl Invite {
    fn encode(&self, help: Option<&str>) -> String {
        let raw = |v: Result<Vec<u8>, _>| BASE64URL_NOPAD.encode(&v.unwrap_or_default());
        match help {
            Some(name) => format!("cdr2-{}", raw(postcard::to_allocvec(&(self, name)))),
            None => format!("cd2-{}", raw(postcard::to_allocvec(self))),
        }
    }

    fn parse(s: &str) -> Option<(Self, Code)> {
        let s = bare(s);
        let raw = |s: &str| BASE64URL_NOPAD.decode(s.as_bytes()).ok();
        if let Some(s) = s.strip_prefix("cdr2-") {
            let (i, name): (Self, String) = postcard::from_bytes(&raw(s)?).ok()?;
            return Some((i, Code::Help(tidy(&name))));
        }
        Some((postcard::from_bytes(&raw(s.strip_prefix("cd2-")?)?).ok()?, Code::Pair))
    }

    fn addr(&self) -> Option<EndpointAddr> {
        let mut a = EndpointAddr::new(EndpointId::from_bytes(&self.id).ok()?);
        let relay = if self.relay.contains(':') { self.relay.clone() } else { format!("{}{}{}", near.0, self.relay, near.1) };
        if !self.relay.is_empty()
            && let Ok(r) = relay.parse::<RelayUrl>()
        {
            a = a.with_relay_url(r);
        }
        for i in &self.addrs {
            a = a.with_ip_addr(SocketAddr::from(*i));
        }
        Some(a)
    }
}

/// Chat apps like to add line breaks and quotes.
pub fn bare(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect()
}

/// A name someone else chose, fit to be shown.
pub fn tidy(name: &str) -> String {
    let odd =
        |c: &char| !c.is_control() && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}');
    let s: String = name.chars().filter(odd).take(40).collect();
    let s = s.trim();
    if s.is_empty() { "Someone".into() } else { s.into() }
}

pub fn read(code: &str) -> Option<Code> {
    let s = bare(code);
    if s.starts_with("cd1-") || s.starts_with("cdr1-") {
        return Some(Code::Old);
    }
    if let Some((_, help)) = short(&s) {
        // whose agent it is only the door can tell
        return Some(if help { Code::Help(String::new()) } else { Code::Pair });
    }
    if crate::pals::parse(&s).is_some() {
        return Some(Code::Friend);
    }
    Invite::parse(&s).map(|c| c.1)
}

#[derive(Serialize, Deserialize)]
struct Hello {
    v: u16,
    key: [u8; 16],
    name: String,
    agent: String,
    seen: u64,
    card: Option<Card>,
    #[serde(default)]
    files: bool,
}

#[derive(Serialize, Deserialize)]
enum Welcome {
    Yes {
        name: String,
        agent: String,
        task: String,
        seen: u64,
        card: Option<Card>,
        #[serde(default)]
        files: bool,
    },
    No(String),
    /// a person has to say yes first
    Wait,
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
        let short = |b: &Body| matches!(b, Body::State { .. } | Body::Part { .. } | Body::Bye | Body::Frame(_));
        if short(&b) || matches!(&b, Body::Chat(_, b) if short(b)) {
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

pub async fn put<T: Serialize>(s: &mut SendStream, v: &T) -> Result<(), String> {
    let b = serde_json::to_vec(v).map_err(|e| e.to_string())?;
    s.write_all(&(b.len() as u32).to_be_bytes()).await.map_err(|e| e.to_string())?;
    s.write_all(&b).await.map_err(|e| e.to_string())
}

pub async fn get<T: DeserializeOwned>(r: &mut RecvStream) -> Result<T, String> {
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

/// Every address a friend could find `ep` at, the most useful first.
pub fn doors(ep: &Endpoint) -> Vec<([u8; 4], u16)> {
    // iroh may skip VPN adapters, so add every one of them ourselves
    let port = ep.bound_sockets().iter().find(|s| s.is_ipv4()).map(|s| s.port());
    let mut v: Vec<(Ipv4Addr, u16)> = port.into_iter().flat_map(|p| ways().into_iter().map(move |(_, a)| (a, p))).collect();
    v.extend(ep.addr().ip_addrs().filter_map(|a| match a {
        SocketAddr::V4(a) => Some((*a.ip(), a.port())),
        _ => None,
    }));
    let rank =
        |a: &Ipv4Addr| ["Radmin VPN", "Tailscale", "Direct", "Local network"].iter().position(|l| *l == label(IpAddr::V4(*a)));
    v.sort_by_key(|(a, p)| (rank(a), *a, *p));
    v.dedup();
    v.truncate(8);
    v.into_iter().map(|(a, p)| (a.octets(), p)).collect()
}

fn path(c: &Connection, id: u32) -> Option<Ev> {
    let l = c.paths();
    let p = l.iter().find(|p| p.is_selected())?;
    let name = match p.remote_addr() {
        TransportAddr::Relay(_) => "Relay",
        TransportAddr::Ip(a) => label(a.ip().to_canonical()),
        _ => "Direct",
    };
    Some(Ev::Path { id, label: name.into(), ms: p.rtt().as_millis() as u32 })
}

#[derive(PartialEq)]
enum Quit {
    Lost,
    Over,
}

async fn pump(
    id: u32,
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
                    let _ = ev.send(Ev::Msg(id, b));
                }
                continue;
            }
            _ = tick.tick() => {
                // both sides tick, so silence means the line is gone
                if heard.elapsed() > Duration::from_secs(14) {
                    break Quit::Lost;
                }
                if let Some(p) = path(c, id) {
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

fn start<F>(f: F, ev: UnboundedSender<Ev>)
where
    F: Future<Output = Result<(), String>> + Send + 'static,
{
    tokio::spawn(async move {
        let _ = ev.send(match f.await {
            Ok(()) => Ev::Over,
            Err(e) => Ev::Fail(e),
        });
    });
}

/// `help` is for a code that lets our agent work on the PC of whoever joins.
pub fn host(me: Me, task: String, help: bool, o: Opts, ev: UnboundedSender<Ev>) -> Link {
    let (tx, out) = unbounded_channel();
    let desk = Arc::new(Desk::default());
    start(serve(me, task, help, o, desk.clone(), out, ev.clone()), ev);
    Link { tx, desk }
}

/// Someone who came through the door, with what they said first.
struct Guest {
    c: Connection,
    s: SendStream,
    r: RecvStream,
    hi: Hello,
}

/// A place in the session. It stays taken while the line is down.
struct Seat {
    key: [u8; 16],
    who: EndpointId,
    out: UnboundedSender<Body>,
    back: UnboundedSender<Guest>,
}

fn same(a: &[u8; 16], b: &[u8; 16]) -> bool {
    a.iter().zip(b).fold(0, |n, (x, y)| n | (x ^ y)) == 0
}

async fn refuse(mut g: Guest, why: &str) {
    let _ = put(&mut g.s, &Welcome::No(why.into())).await;
    let _ = g.s.finish();
    let _ = timeout(Duration::from_secs(2), g.c.closed()).await;
}

async fn greet(inc: iroh::endpoint::Incoming, tx: UnboundedSender<Guest>) {
    let Ok(Ok(c)) = timeout(Duration::from_secs(20), inc.into_future()).await else { return };
    let hi = timeout(Duration::from_secs(15), async {
        let (s, mut r) = c.accept_bi().await.map_err(|e| e.to_string())?;
        let h: Hello = get(&mut r).await?;
        Ok::<_, String>((s, r, h))
    });
    if let Ok(Ok((s, r, hi))) = hi.await {
        let _ = tx.send(Guest { c, s, r, hi });
    }
}

/// Keeps one guest supplied, over as many connections as it takes.
async fn seat(
    id: u32,
    me: Me,
    task: String,
    mut back: UnboundedReceiver<Guest>,
    mut out: UnboundedReceiver<Body>,
    ev: UnboundedSender<Ev>,
) -> u32 {
    let mut carry = Carry::default();
    loop {
        let mut g = tokio::select! {
            g = back.recv() => match g { Some(g) => g, None => return id },
            b = out.recv() => match b {
                Some(b) => { carry.frame(b); continue }
                None => return id,
            },
        };
        carry.acked(g.hi.seen);
        let yes = Welcome::Yes {
            name: me.name.clone(),
            agent: me.agent.clone(),
            task: task.clone(),
            seen: carry.seen,
            card: me.card.clone(),
            files: true,
        };
        if put(&mut g.s, &yes).await.is_err() {
            continue;
        }
        let _ =
            ev.send(Ev::Up { id, name: tidy(&g.hi.name), agent: tidy_agent(&g.hi.agent), task: task.clone(), card: g.hi.card, files: g.hi.files });
        if pump(id, &g.c, &mut g.s, g.r, &mut carry, &mut out, &ev).await == Quit::Over {
            return id;
        }
        let _ = ev.send(Ev::Down(id));
    }
}

/// Someone without an agent has no name for it.
fn tidy_agent(a: &str) -> String {
    if a.is_empty() { String::new() } else { tidy(a) }
}

async fn serve(
    me: Me,
    task: String,
    help: bool,
    o: Opts,
    desk: Arc<Desk>,
    mut cmds: UnboundedReceiver<Cmd>,
    ev: UnboundedSender<Ev>,
) -> Result<(), String> {
    let ep = bind(o).await?;
    let online = async { o.relay && timeout(Duration::from_secs(12), ep.online()).await.is_ok() };
    let (relay, way) = tokio::join!(online, async { if o.relay { open().await } else { None } });
    let key = fresh();
    let url = ep.addr().relay_urls().next().map(|r| r.to_string()).unwrap_or_default();
    let short = url.strip_prefix(near.0).and_then(|u| u.strip_suffix(near.1)).map(str::to_owned);
    let addrs = if o.direct { doors(&ep) } else { vec![] };
    let invite = Invite { id: *ep.id().as_bytes(), key, relay: short.unwrap_or(url), addrs };
    let help = help.then(|| me.name.clone());
    let mut code = invite.encode(help.as_deref());
    // closes the door when the session is over
    let mut keeper = tokio::task::JoinSet::new();
    if let Some((w, ep)) = way.filter(|_| relay) {
        keeper.spawn(hand(ep, code));
        code = spell(&w, help.is_some());
    }
    *desk.base.lock().unwrap() = Some((invite, help));
    let _ = ev.send(Ev::Code { code, relay });

    let (gtx, mut guests) = unbounded_channel::<Guest>();
    let mut seats: HashMap<u32, Seat> = HashMap::new();
    let mut knocks: HashMap<u32, Guest> = HashMap::new();
    let mut work = tokio::task::JoinSet::new();
    let (mut last, mut used) = (0u32, false);
    loop {
        // who gets a seat now, with a number
        let (id, g) = tokio::select! {
            i = ep.accept() => match i {
                Some(i) => { tokio::spawn(greet(i, gtx.clone())); continue }
                None => return Err("The network socket closed".into()),
            },
            Some(Ok(id)) = work.join_next() => {
                seats.remove(&id);
                let _ = ev.send(Ev::Left(id));
                continue;
            }
            c = cmds.recv() => match c {
                Some(Cmd::Send(to, b)) => {
                    for (id, s) in &seats {
                        if to.is_none_or(|t| t == *id) {
                            let _ = s.out.send(b.clone());
                        }
                    }
                    continue;
                }
                Some(Cmd::Let(id, yes)) => match knocks.remove(&id) {
                    Some(g) if yes => (id, g),
                    Some(g) => { tokio::spawn(refuse(g, "They declined.")); continue }
                    None => continue,
                },
                None => {
                    for (_, g) in knocks.drain() {
                        tokio::spawn(refuse(g, "The session is over."));
                    }
                    // without these every seat says goodbye by itself
                    seats.clear();
                    let _ = timeout(Duration::from_secs(3), async { while work.join_next().await.is_some() {} }).await;
                    ep.close().await;
                    return Ok(());
                }
            },
            Some(g) = guests.recv() => {
                let who = g.c.remote_id();
                if let Some(s) = seats.values().find(|s| s.who == who && same(&s.key, &g.hi.key)) {
                    let _ = s.back.send(g);
                    continue;
                }
                let friend = desk.keys.lock().unwrap().iter().any(|k| same(k, &g.hi.key));
                let no = if g.hi.v != version {
                    Some("You and your friend have different versions of Duobug. Update both.")
                } else if !friend && !same(&key, &g.hi.key) {
                    Some("That invite code is not valid any more. Ask for a new one.")
                } else if seats.len() + 1 >= most {
                    Some("This session is full.")
                } else {
                    None
                };
                if let Some(why) = no {
                    tokio::spawn(refuse(g, why));
                    continue;
                }
                knocks.retain(|_, k| k.c.remote_id() != who && k.c.close_reason().is_none());
                last += 1;
                if friend {
                    desk.keys.lock().unwrap().remove(&g.hi.key);
                } else if used {
                    if knocks.len() >= most {
                        tokio::spawn(refuse(g, "Too many people are waiting to join."));
                        continue;
                    }
                    let mut g = g;
                    if put(&mut g.s, &Welcome::Wait).await.is_ok() {
                        let _ = ev.send(Ev::Knock { id: last, name: tidy(&g.hi.name), agent: tidy_agent(&g.hi.agent) });
                        knocks.insert(last, g);
                    }
                    continue;
                }
                used |= !friend;
                (last, g)
            }
        };
        let (out, orx) = unbounded_channel();
        let (back, brx) = unbounded_channel();
        seats.insert(id, Seat { key: g.hi.key, who: g.c.remote_id(), out, back: back.clone() });
        let _ = back.send(g);
        work.spawn(seat(id, me.clone(), task.clone(), brx, orx, ev.clone()));
    }
}

pub fn join(me: Me, code: &str, o: Opts, ev: UnboundedSender<Ev>) -> Option<Link> {
    if Invite::parse(code).is_none() {
        short(code)?;
    }
    let (tx, mut cmds) = unbounded_channel();
    // a guest only ever talks to the host
    let (say, out) = unbounded_channel();
    tokio::spawn(async move {
        while let Some(c) = cmds.recv().await {
            if let Cmd::Send(_, b) = c {
                let _ = say.send(b);
            }
        }
    });
    start(visit(me, code.into(), o, out, ev.clone()), ev);
    Some(Link { tx, desk: Default::default() })
}

async fn visit(me: Me, code: String, o: Opts, mut out: UnboundedReceiver<Body>, ev: UnboundedSender<Ev>) -> Result<(), String> {
    let mut carry = Carry::default();
    let mut found = Invite::parse(&code);
    if found.is_none() {
        let look = find(&code, o);
        tokio::pin!(look);
        let long = loop {
            tokio::select! {
                l = &mut look => break l?,
                b = out.recv() => match b {
                    Some(b) => { carry.frame(b); }
                    None => return Ok(()),
                },
            }
        };
        found = Invite::parse(&long);
    }
    let broken = "That invite code is broken. Ask for a new one.";
    let i = found.ok_or(broken)?.0;
    let (key, to) = (i.key, i.addr().ok_or(broken)?);
    let ep = bind(o).await?;
    let (mut ever, mut tries) = (false, 0u32);
    loop {
        let hello =
            Hello { v: version, key, name: me.name.clone(), agent: me.agent.clone(), seen: carry.seen, card: me.card.clone(), files: true };
        let dial = async {
            let first = timeout(Duration::from_secs(25), async {
                let c = ep.connect(to.clone(), alpn).await.map_err(|e| e.to_string())?;
                let (mut s, mut r) = c.open_bi().await.map_err(|e| e.to_string())?;
                put(&mut s, &hello).await?;
                let w: Welcome = get(&mut r).await?;
                Ok::<_, String>((c, s, r, w))
            });
            let (c, s, mut r, mut w) = first.await.map_err(|e| e.to_string())??;
            if matches!(w, Welcome::Wait) {
                let _ = ev.send(Ev::Wait);
                w = match timeout(Duration::from_secs(600), get(&mut r)).await {
                    Ok(w) => w?,
                    Err(_) => Welcome::No("Nobody answered. Ask them to let you in and try again.".into()),
                };
            }
            Ok::<_, String>((c, s, r, w))
        };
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
            Ok((c, mut s, r, Welcome::Yes { name, agent, task, seen, card, files })) => {
                (ever, tries) = (true, 0);
                carry.acked(seen);
                let _ = ev.send(Ev::Up { id: 0, name: tidy(&name), agent: tidy_agent(&agent), task, card, files });
                if pump(0, &c, &mut s, r, &mut carry, &mut out, &ev).await == Quit::Over {
                    ep.close().await;
                    return Ok(());
                }
                let _ = ev.send(Ev::Down(0));
            }
            Ok((c, _, _, Welcome::No(why))) => {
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
            relay: "euc1-1".into(),
            addrs: vec![([26, 1, 2, 3], 4000)],
        };
        for (help, kind) in [(None, Code::Pair), (Some("Omar"), Code::Help("Omar".into()))] {
            let c = i.encode(help);
            let messy = format!("\"{}\n{}\" ", &c[..40], &c[40..]);
            let (back, what) = Invite::parse(&messy).unwrap();
            assert_eq!((back.id, back.key, back.addrs.len(), what), (i.id, i.key, 1, kind));
            let a = back.addr().unwrap();
            assert_eq!(a.relay_urls().next().unwrap().to_string(), "https://euc1-1.relay.n0.iroh.link./");
        }
        assert!(i.encode(None).len() < 100);
        assert!(["hello", "cd2-abc", "cdr2-abc"].iter().all(|c| read(c).is_none()));
        assert_eq!(read("cd1-abc"), Some(Code::Old));
    }

    #[test]
    fn short_codes_forgive_typing() {
        let w = *b"J38WQEHH2";
        assert_eq!(spell(&w, false), "DUOBUG-J38WQ-EHH2");
        for s in ["DUOBUG-J38WQ-EHH2", " duobug j38wq ehh2\n", "\"DuobugJ38WQEHH2\""] {
            assert_eq!((short(s), read(s)), (Some((w, false)), Some(Code::Pair)), "{s}");
        }
        assert_eq!(short("remote-olu00-0000"), Some((*b"01V000000", true)));
        assert_eq!(read(&spell(&w, true)), Some(Code::Help(String::new())));
        assert!(["DUOBUG-J38WQ-EHH", "DUOBUG-J38WQ-EHH22", "J38WQ-EHH2"].iter().all(|s| read(s).is_none()));
        assert_ne!(cut(&w).public(), cut(b"J38WQEHH3").public());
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
