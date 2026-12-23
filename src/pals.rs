//! The friend list. Every Duobug has a key of its own that stays the same, and friends know each
//! other by it. There is no server and no account: the apps of two friends keep one quiet line
//! open while both run, and requests and invites go over that.

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use data_encoding::BASE64URL_NOPAD;
use iroh::address_lookup::{N0_DNS_PKARR_RELAY_PROD, PkarrPublisher, PkarrRelayClient};
use iroh::endpoint::{Connection, presets};
use iroh::endpoint_info::{EndpointData, EndpointInfo};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayMode, SecretKey};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::oneshot;
use tokio::time::timeout;

use crate::net::{self, Code, Opts, Word, tidy};
use crate::proc::Wake;

const alpn: &[u8] = b"codebug/friend/1";
/// The same every time when it is free, so an address on a VPN stays right.
const port: u16 = 47615;
const full: usize = 30;

/// How to find someone: their public key, and where they were last.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub id: String,
    pub addrs: Vec<([u8; 4], u16)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Friend {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub addrs: Vec<([u8; 4], u16)>,
    /// we said yes, and their app does not know it yet
    #[serde(default)]
    pub owed: bool,
    #[serde(skip)]
    pub on: bool,
    /// in a session right now
    #[serde(skip)]
    pub busy: bool,
}

/// What is kept on disk.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Book {
    key: String,
    friends: Vec<Friend>,
    /// people we asked, who did not answer yet
    asked: Vec<Card>,
}

/// Someone wants to be friends.
#[derive(Clone, Debug)]
pub struct Wish {
    pub card: Card,
    pub name: String,
}

/// A friend wants us in a session.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub id: String,
    pub name: String,
    pub task: String,
    /// their agent would work on this PC
    pub far: bool,
    pub code: String,
    /// they want us to open a past session again, there is no code yet
    pub again: bool,
}

#[derive(Default)]
pub struct List {
    /// our own card, once we can be reached
    pub me: Option<Card>,
    pub friends: Vec<Friend>,
    pub asked: Vec<Card>,
    pub wishes: Vec<Wish>,
    pub calls: Vec<Call>,
    /// who got an invite from us, and what became of it
    pub sent: HashMap<String, Sent>,
    /// the friend codes of us and of people who are not friends yet
    pub codes: HashMap<String, String>,
    /// short words for the user, taken away once shown
    pub news: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sent {
    Going,
    There,
    Lost,
    No,
}

pub enum Do {
    /// the name others see, and whether we are in a session
    Me(String, bool),
    /// by their friend code
    Add(String),
    Meet(Card),
    Yes(String),
    No(String),
    Drop(String),
    Call {
        to: String,
        code: String,
        task: String,
        far: bool,
    },
    /// asks someone to go on with a past session that needs their agent
    Want {
        to: String,
        task: String,
    },
    /// takes back every invite that is still open
    Hang,
    /// answers an invite: going there or not
    Reply(String, bool),
    Quit,
}

#[derive(Serialize, Deserialize)]
enum Req {
    Hi,
    /// wants to be friends
    Ask,
    /// said yes to that
    Yes,
    Call {
        code: String,
        task: String,
        far: bool,
    },
    Hang {
        code: String,
    },
    No {
        code: String,
    },
    Bye,
    /// since 2.2
    Want {
        task: String,
    },
}

#[derive(Serialize, Deserialize)]
struct Note {
    name: String,
    busy: bool,
    addrs: Vec<([u8; 4], u16)>,
    req: Req,
}

#[derive(Default, Serialize, Deserialize)]
struct Ans {
    ok: bool,
    name: String,
    busy: bool,
}

/// The code people give each other to become friends. It is no secret, a friend still has to say
/// yes. The short one is made from the key, so it never changes and nobody else can claim it.
#[derive(Debug, PartialEq)]
pub enum Tag {
    Short(Word),
    /// the whole key, the only kind there was before 2.2
    Long(String),
}

pub fn long(id: &str) -> String {
    format!("cdf-{id}")
}

pub fn parse(s: &str) -> Option<Tag> {
    if let Some(w) = net::plain(s).strip_prefix("PAL").and_then(net::typed) {
        return Some(Tag::Short(w));
    }
    let s = net::bare(s);
    let id = s.strip_prefix("cdf-")?;
    key(id).map(|_| Tag::Long(id.to_owned()))
}

fn tag(id: &str) -> Word {
    net::pick(&net::slow("duobug friend code 1", id.as_bytes()))
}

fn spell(w: &Word) -> String {
    let s = String::from_utf8_lossy(w);
    format!("PAL-{}-{}-{}", &s[..3], &s[3..6], &s[6..])
}

/// The key of the sign that stands where the short code leads.
fn sign(w: &Word) -> SecretKey {
    SecretKey::from_bytes(&net::slow("duobug friend sign 1", w))
}

/// Puts up the sign with our own key on it. It stays readable for a while after we are gone.
fn post(ep: &Endpoint, sign: SecretKey, me: &str) -> Option<PkarrPublisher> {
    let b = PkarrPublisher::n0_dns().dns_resolver(ep.dns_resolver().ok()?.clone());
    let p = b.republish_interval(Duration::from_secs(1800)).build(sign, ep.tls_config().clone());
    p.update_endpoint_data(&EndpointData::new(vec![]).with_user_data(me.parse().ok()?));
    Some(p)
}

/// Whose short code this is.
async fn find(ep: &Endpoint, w: Word) -> Option<String> {
    let at = tokio::task::spawn_blocking(move || sign(&w).public()).await.ok()?;
    let web = PkarrRelayClient::new(
        N0_DNS_PKARR_RELAY_PROD.parse().ok()?,
        ep.tls_config().clone(),
        ep.dns_resolver().ok()?.clone(),
    );
    let got = timeout(Duration::from_secs(15), web.resolve(at)).await.ok()?.ok()?;
    let id = EndpointInfo::from_pkarr_signed_packet(&got).ok()?.user_data()?.to_string();
    // whoever knows the code could put up a sign, but only the real key leads back to the code
    let good = tokio::task::spawn_blocking(move || (key(&id).is_some() && tag(&id) == w).then_some(id));
    good.await.ok()?
}

fn key(id: &str) -> Option<EndpointId> {
    let raw = BASE64URL_NOPAD.decode(id.as_bytes()).ok()?;
    EndpointId::from_bytes(&raw.try_into().ok()?).ok()
}

fn word(id: EndpointId) -> String {
    BASE64URL_NOPAD.encode(id.as_bytes())
}

#[derive(Clone)]
pub struct Pals {
    pub list: Arc<Mutex<List>>,
    tx: UnboundedSender<Do>,
}

impl Pals {
    /// `home` is the folder for the key and the list, without one nothing is kept.
    pub fn start(rt: &tokio::runtime::Handle, wake: Wake, name: String, home: Option<PathBuf>, o: Opts) -> Self {
        let list = Arc::new(Mutex::new(List::default()));
        let (tx, rx) = unbounded_channel();
        let (etx, erx) = unbounded_channel();
        let desk = Desk {
            list: list.clone(),
            wake,
            home,
            o,
            name,
            busy: false,
            asked: vec![],
            ep: None,
            lines: HashMap::new(),
            todo: HashMap::new(),
            deaf: HashSet::new(),
            open: HashMap::new(),
            post: None,
            tx: etx,
        };
        rt.spawn(desk.run(rx, erx));
        Self { list, tx }
    }

    /// Nobody can reach us and we reach nobody.
    pub fn off() -> Self {
        Self { list: Default::default(), tx: unbounded_channel().0 }
    }

    pub fn act(&self, d: Do) {
        let _ = self.tx.send(d);
    }
}

enum Ev {
    /// a new line, or none when they can't be reached. `mine` when we opened it
    Line {
        id: String,
        c: Option<Connection>,
        mine: bool,
    },
    Cut {
        id: String,
        n: usize,
    },
    Said {
        id: String,
        note: Note,
        back: oneshot::Sender<Ans>,
    },
    Told {
        id: String,
        req: Req,
        ans: Option<Ans>,
    },
    /// someone's short code, and for our own the key of the sign
    Tag {
        id: String,
        code: String,
        sign: Option<SecretKey>,
    },
    /// what a short code led to
    Found {
        code: String,
        id: Option<String>,
    },
}

struct Desk {
    list: Arc<Mutex<List>>,
    wake: Wake,
    home: Option<PathBuf>,
    o: Opts,
    name: String,
    busy: bool,
    asked: Vec<Card>,
    ep: Option<Endpoint>,
    lines: HashMap<String, Vec<Connection>>,
    /// waiting for a line that is being opened
    todo: HashMap<String, Vec<Req>>,
    /// people we said no to, they can't ask again until the next start
    deaf: HashSet<String>,
    /// invites that were not answered yet: the code and who got it
    open: HashMap<String, String>,
    /// our sign stands as long as this is kept
    post: Option<PkarrPublisher>,
    tx: UnboundedSender<Ev>,
}

async fn bind(secret: SecretKey, o: Opts) -> Option<Endpoint> {
    let base = || {
        let mut b = Endpoint::builder(presets::N0).secret_key(secret.clone()).alpns(vec![alpn.to_vec()]);
        if !o.relay {
            b = b.relay_mode(RelayMode::Disabled);
        }
        if !o.direct {
            b = b.clear_ip_transports();
        }
        b
    };
    if o.direct
        && let Ok(b) = base().bind_addr(SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)))
        && let Ok(ep) = b.bind().await
    {
        return Some(ep);
    }
    base().bind().await.ok()
}

/// Reads what comes in over a line until it closes.
async fn listen(id: String, c: Connection, tx: UnboundedSender<Ev>) {
    while let Ok((mut s, mut r)) = c.accept_bi().await {
        let Ok(Ok(note)) = timeout(Duration::from_secs(10), net::get::<Note>(&mut r)).await else { break };
        let (back, ans) = oneshot::channel();
        if tx.send(Ev::Said { id: id.clone(), note, back }).is_err() {
            break;
        }
        let Ok(a) = ans.await else { break };
        if net::put(&mut s, &a).await.is_err() {
            break;
        }
        let _ = s.finish();
    }
    let _ = tx.send(Ev::Cut { id, n: c.stable_id() });
}

async fn ask(c: &Connection, note: &Note) -> Option<Ans> {
    let work = async {
        let (mut s, mut r) = c.open_bi().await.ok()?;
        net::put(&mut s, note).await.ok()?;
        let _ = s.finish();
        net::get::<Ans>(&mut r).await.ok()
    };
    timeout(Duration::from_secs(12), work).await.ok()?
}

impl Desk {
    async fn run(mut self, mut rx: UnboundedReceiver<Do>, mut ev: UnboundedReceiver<Ev>) {
        let mut book = self.load();
        let secret = match data_encoding::HEXLOWER.decode(book.key.as_bytes()).ok().and_then(|b| <[u8; 32]>::try_from(b).ok()) {
            Some(b) => SecretKey::from_bytes(&b),
            None => SecretKey::generate(),
        };
        book.key = data_encoding::HEXLOWER.encode(&secret.to_bytes());
        self.asked = book.asked;
        {
            let mut l = self.list.lock().unwrap();
            (l.friends, l.asked) = (book.friends, self.asked.clone());
        }
        self.save(&book.key);
        self.ep = bind(secret, self.o).await;
        let Some(ep) = self.ep.clone() else { return };
        let me = word(ep.id());
        self.label(&me);
        for c in &self.asked {
            self.label(&c.id);
        }
        let mut tick = tokio::time::interval(Duration::from_secs(60));
        let mut n = 0u32;
        loop {
            let old = self.list.lock().unwrap().friends.clone();
            let was = self.asked.clone();
            tokio::select! {
                d = rx.recv() => match d {
                    None | Some(Do::Quit) => {
                        if !self.open.is_empty() {
                            self.hang();
                            tokio::time::sleep(Duration::from_millis(120)).await;
                        }
                        // closing the lines tells friends at once that we are gone
                        let _ = timeout(Duration::from_millis(400), ep.close()).await;
                        return;
                    }
                    Some(d) => self.act(d),
                },
                Some(e) = ev.recv() => self.event(e),
                i = ep.accept() => {
                    let Some(i) = i else { return };
                    let tx = self.tx.clone();
                    tokio::spawn(async move {
                        if let Ok(Ok(c)) = timeout(Duration::from_secs(15), i.into_future()).await {
                            let _ = tx.send(Ev::Line { id: word(c.remote_id()), c: Some(c), mine: false });
                        }
                    });
                }
                _ = tick.tick() => {
                    self.list.lock().unwrap().me = Some(Card { id: me.clone(), addrs: net::doors(&ep) });
                    // whoever comes online calls everyone, so trying again can wait
                    if n < 2 || n.is_multiple_of(5) {
                        self.look();
                    }
                    n += 1;
                }
            }
            let same = {
                let mut l = self.list.lock().unwrap();
                l.asked = self.asked.clone();
                self.asked == was && {
                    let bare = |f: &[Friend]| {
                        f.iter().map(|f| (f.id.clone(), f.name.clone(), f.addrs.clone(), f.owed)).collect::<Vec<_>>()
                    };
                    bare(&l.friends) == bare(&old)
                }
            };
            if !same {
                self.save(&book.key);
            }
            (self.wake)();
        }
    }

    fn file(&self) -> Option<PathBuf> {
        Some(self.home.as_ref()?.join("friends.json"))
    }

    fn load(&self) -> Book {
        let raw = self.file().and_then(|f| std::fs::read(f).ok());
        raw.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn save(&self, secret: &str) {
        let (Some(f), Some(home)) = (self.file(), &self.home) else { return };
        let b = Book { key: secret.into(), friends: self.list.lock().unwrap().friends.clone(), asked: self.asked.clone() };
        let _ = std::fs::create_dir_all(home);
        // written next to it first, a crash in between must not lose the key
        let new = home.join("friends.new");
        if let Ok(b) = serde_json::to_vec_pretty(&b)
            && std::fs::write(&new, b).is_ok()
        {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o600));
            }
            let _ = std::fs::rename(new, f);
        }
    }

    fn up<R>(&self, f: impl FnOnce(&mut List) -> R) -> R {
        f(&mut self.list.lock().unwrap())
    }

    fn friend<R>(&self, id: &str, f: impl FnOnce(&mut Friend) -> R) -> Option<R> {
        self.up(|l| l.friends.iter_mut().find(|p| p.id == id).map(f))
    }

    fn news(&self, s: String) {
        self.up(|l| l.news.push(s));
    }

    fn mine(&self) -> String {
        self.ep.as_ref().map_or(String::new(), |e| word(e.id()))
    }

    /// Works out someone's short code, for the user to see.
    fn label(&self, id: &str) {
        if self.up(|l| l.codes.contains_key(id)) {
            return;
        }
        let (tx, id, me) = (self.tx.clone(), id.to_owned(), id == self.mine());
        tokio::task::spawn_blocking(move || {
            let w = tag(&id);
            let _ = tx.send(Ev::Tag { id, code: spell(&w), sign: me.then(|| sign(&w)) });
        });
    }

    /// Calls everyone we have no line to.
    fn look(&mut self) {
        let mut all: Vec<Card> =
            self.up(|l| l.friends.iter().map(|f| Card { id: f.id.clone(), addrs: f.addrs.clone() }).collect());
        all.extend(self.asked.clone());
        for c in all {
            if !self.lines.contains_key(&c.id) && !self.todo.contains_key(&c.id) {
                self.todo.insert(c.id.clone(), vec![]);
                self.dial(c);
            }
        }
    }

    fn dial(&self, c: Card) {
        let (Some(ep), Some(id)) = (self.ep.clone(), key(&c.id)) else { return };
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let mut to = EndpointAddr::new(id);
            for a in c.addrs.iter().take(8) {
                to = to.with_ip_addr(SocketAddr::from(*a));
            }
            let got = timeout(Duration::from_secs(15), ep.connect(to, alpn)).await;
            let _ = tx.send(Ev::Line { id: c.id, c: got.ok().and_then(|c| c.ok()), mine: true });
        });
    }

    /// Over the open line, or a new one.
    fn send(&mut self, id: &str, req: Req) {
        if let Some(c) = self.lines.get(id).and_then(|l| l.last()).cloned() {
            let addrs = self.up(|l| l.me.as_ref().map(|m| m.addrs.clone()).unwrap_or_default());
            let note = Note { name: self.name.clone(), busy: self.busy, addrs, req };
            let (tx, id) = (self.tx.clone(), id.to_owned());
            tokio::spawn(async move {
                let ans = ask(&c, &note).await;
                let _ = tx.send(Ev::Told { id, req: note.req, ans });
            });
            return;
        }
        let trying = self.todo.contains_key(id);
        self.todo.entry(id.into()).or_default().push(req);
        if !trying {
            let known = self.friend(id, |f| f.addrs.clone());
            let addrs = known.or_else(|| self.asked.iter().find(|c| c.id == id).map(|c| c.addrs.clone()));
            self.dial(Card { id: id.into(), addrs: addrs.unwrap_or_default() });
        }
    }

    /// Both sides agreed.
    fn befriend(&mut self, card: Card, name: &str, owed: bool) {
        self.asked.retain(|c| c.id != card.id);
        let on = self.lines.contains_key(&card.id);
        self.up(|l| {
            l.wishes.retain(|w| w.card.id != card.id);
            if l.friends.iter().all(|f| f.id != card.id) {
                l.friends.push(Friend { id: card.id, name: name.into(), addrs: card.addrs, owed, on, busy: false });
                l.news.push(format!("You and {name} are friends now"));
            }
        });
    }

    fn act(&mut self, d: Do) {
        match d {
            Do::Me(name, busy) => {
                if (&self.name, self.busy) != (&name, busy) {
                    (self.name, self.busy) = (name, busy);
                    let on: Vec<String> = self.up(|l| l.friends.iter().filter(|f| f.on).map(|f| f.id.clone()).collect());
                    for id in on {
                        self.send(&id, Req::Hi);
                    }
                }
            }
            Do::Add(s) => match parse(&s) {
                Some(Tag::Long(id)) => self.act(Do::Meet(Card { id, addrs: vec![] })),
                Some(Tag::Short(w)) => {
                    let (Some(ep), tx, code) = (self.ep.clone(), self.tx.clone(), spell(&w)) else { return };
                    self.news(format!("Looking for {code}"));
                    tokio::spawn(async move {
                        let id = find(&ep, w).await;
                        let _ = tx.send(Ev::Found { code, id });
                    });
                }
                None => self.news("That is not a friend code. It looks like PAL-K7Q-2MX-4TB".into()),
            },
            Do::Meet(c) => {
                if c.id == self.mine() {
                    return self.news("That is your own friend code".into());
                }
                if let Some(name) = self.friend(&c.id, |f| f.name.clone()) {
                    return self.news(format!("{name} is already your friend"));
                }
                if self.up(|l| l.wishes.iter().any(|w| w.card.id == c.id)) {
                    return self.act(Do::Yes(c.id));
                }
                if self.asked.iter().all(|a| a.id != c.id) && self.asked.len() < full {
                    self.asked.push(c.clone());
                }
                self.deaf.remove(&c.id);
                self.label(&c.id);
                self.send(&c.id, Req::Ask);
            }
            Do::Yes(id) => {
                let w = self.up(|l| l.wishes.iter().position(|w| w.card.id == id).map(|n| l.wishes.remove(n)));
                if let Some(w) = w {
                    self.befriend(w.card, &w.name, true);
                    self.send(&id, Req::Yes);
                }
            }
            Do::No(id) => {
                self.up(|l| l.wishes.retain(|w| w.card.id != id));
                self.deaf.insert(id);
            }
            Do::Drop(id) => {
                let had = self.up(|l| {
                    let n = l.friends.len();
                    l.friends.retain(|f| f.id != id);
                    l.calls.retain(|c| c.id != id);
                    n != l.friends.len()
                });
                self.asked.retain(|c| c.id != id);
                if had && self.lines.contains_key(&id) {
                    self.send(&id, Req::Bye);
                }
            }
            Do::Call { to, code, task, far } => {
                self.open.insert(code.clone(), to.clone());
                self.up(|l| l.sent.insert(to.clone(), Sent::Going));
                self.send(&to, Req::Call { code, task: task.chars().take(300).collect(), far });
            }
            Do::Want { to, task } => self.send(&to, Req::Want { task: task.chars().take(300).collect() }),
            Do::Hang => self.hang(),
            Do::Reply(code, yes) => {
                let c = self.up(|l| l.calls.iter().position(|c| c.code == code).map(|n| l.calls.remove(n)));
                if let Some(c) = c.filter(|c| !yes && !c.again) {
                    self.send(&c.id, Req::No { code });
                }
            }
            Do::Quit => {}
        }
    }

    fn hang(&mut self) {
        for (code, to) in std::mem::take(&mut self.open) {
            if self.lines.contains_key(&to) {
                self.send(&to, Req::Hang { code });
            }
        }
        self.up(|l| l.sent.clear());
    }

    fn event(&mut self, e: Ev) {
        match e {
            Ev::Line { id, c: None, .. } => {
                for r in self.todo.remove(&id).unwrap_or_default() {
                    self.told(&id, r, None);
                }
            }
            Ev::Line { id, c: Some(c), mine } => {
                let known = self.friend(&id, |f| f.owed);
                let asked = self.asked.iter().any(|a| a.id == id);
                if !mine && known.is_none() && !asked {
                    if self.lines.len() > 100 {
                        return c.close(0u32.into(), b"");
                    }
                    // a stranger gets a moment to say what they want
                    let c = c.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(Duration::from_secs(20)).await;
                        c.close(0u32.into(), b"");
                    });
                }
                tokio::spawn(listen(id.clone(), c.clone(), self.tx.clone()));
                self.lines.entry(id.clone()).or_default().push(c);
                if !mine {
                    return;
                }
                // first who we are, then what we came for
                let hi = match known {
                    Some(true) => Some(Req::Yes),
                    Some(false) => Some(Req::Hi),
                    None => None,
                };
                let rest = self.todo.remove(&id).unwrap_or_default();
                if hi.is_none() && asked && rest.is_empty() {
                    return self.send(&id, Req::Ask);
                }
                for r in hi.into_iter().chain(rest) {
                    self.send(&id, r);
                }
            }
            Ev::Cut { id, n } => {
                if let Some(l) = self.lines.get_mut(&id) {
                    l.retain(|c| c.stable_id() != n);
                    if l.is_empty() {
                        self.lines.remove(&id);
                        self.up(|l| l.calls.retain(|c| c.id != id || c.again));
                        let was = self.friend(&id, |f| (std::mem::take(&mut f.on), f.addrs.clone()));
                        // may have been the line and not the friend, so look once more
                        if let Some((true, addrs)) = was
                            && !self.todo.contains_key(&id)
                        {
                            self.todo.insert(id.clone(), vec![]);
                            self.dial(Card { id, addrs });
                        }
                    }
                }
            }
            Ev::Told { id, req, ans } => self.told(&id, req, ans),
            Ev::Tag { id, code, sign } => {
                if let (Some(ep), Some(s)) = (&self.ep, sign) {
                    self.post = post(ep, s, &id);
                }
                self.up(|l| l.codes.insert(id, code));
            }
            Ev::Found { id: Some(id), .. } => self.act(Do::Meet(Card { id, addrs: vec![] })),
            Ev::Found { code, .. } => {
                self.news(format!("Found nobody with the code {code}. Check the letters and your internet"));
            }
            Ev::Said { id, note, back } => {
                let ok = self.said(&id, note);
                // a stranger learns nothing about us
                let ans = match ok && self.friend(&id, |_| ()).is_some() {
                    true => Ans { ok, name: self.name.clone(), busy: self.busy },
                    false => Ans { ok, ..Default::default() },
                };
                let _ = back.send(ans);
            }
        }
    }

    /// What became of something we sent.
    fn told(&mut self, id: &str, req: Req, ans: Option<Ans>) {
        let ok = ans.as_ref().is_some_and(|a| a.ok);
        if let Some(a) = ans.filter(|a| a.ok && !a.name.is_empty()) {
            self.friend(id, |f| (f.name, f.busy, f.on) = (tidy(&a.name), a.busy, true));
        }
        match req {
            Req::Yes if ok => {
                self.friend(id, |f| f.owed = false);
            }
            Req::Ask => {
                let s = if ok {
                    "Your request is there. Now they have to say yes"
                } else {
                    "They are not online right now. Duobug keeps trying"
                };
                self.news(s.into());
            }
            Req::Call { code, .. } => {
                if !ok {
                    self.open.remove(&code);
                }
                self.up(|l| {
                    if l.sent.contains_key(id) {
                        l.sent.insert(id.into(), if ok { Sent::There } else { Sent::Lost });
                    }
                });
            }
            Req::Want { .. } => {
                let name = self.friend(id, |f| f.name.clone()).unwrap_or_default();
                self.news(match ok {
                    true => format!("{name} knows that you want to go on"),
                    false => format!("Could not tell {name}. They may need the newest Duobug"),
                });
            }
            _ => {}
        }
    }

    /// Someone told us something. The line itself proves who it is.
    fn said(&mut self, id: &str, note: Note) -> bool {
        let name = tidy(&note.name);
        let addrs: Vec<_> = note.addrs.into_iter().take(8).collect();
        let friend = self.friend(id, |f| {
            (f.name, f.busy, f.on) = (name.clone(), note.busy, true);
            if !addrs.is_empty() {
                f.addrs = addrs.clone();
            }
        });
        let card = Card { id: id.into(), addrs };
        match note.req {
            // their list may have been lost, so say yes again
            Req::Ask if friend.is_some() => self.send(id, Req::Yes),
            Req::Ask if self.asked.iter().any(|a| a.id == id) => {
                self.befriend(card, &name, true);
                self.send(id, Req::Yes);
            }
            Req::Ask => {
                if self.deaf.contains(id) {
                    return true;
                }
                self.label(id);
                return self.up(|l| {
                    if let Some(w) = l.wishes.iter_mut().find(|w| w.card.id == id) {
                        w.name = name;
                    } else if l.wishes.len() < full {
                        l.wishes.push(Wish { card, name });
                    }
                    true
                });
            }
            Req::Yes if friend.is_none() => {
                if self.asked.iter().all(|a| a.id != id) {
                    return false;
                }
                self.befriend(card, &name, false);
            }
            Req::Hi | Req::Yes if friend.is_some() => {}
            _ if friend.is_none() => return false,
            Req::Call { code, task, far } => {
                let fits = match net::read(&code) {
                    Some(Code::Pair) => !far,
                    Some(Code::Help(_)) => far,
                    _ => false,
                };
                if !fits || code.len() > 2000 {
                    return false;
                }
                let task = task.chars().filter(|c| !c.is_control()).take(300).collect();
                self.up(|l| {
                    l.calls.retain(|c| c.id != id);
                    l.calls.push(Call { id: id.into(), name, task, far, code, again: false });
                });
            }
            Req::Want { .. } if friend.is_none() => return false,
            Req::Want { task } => {
                let task = task.chars().filter(|c| !c.is_control()).take(300).collect();
                self.up(|l| {
                    l.calls.retain(|c| c.id != id);
                    l.calls.push(Call { id: id.into(), name, task, far: false, code: format!("again {id}"), again: true });
                });
            }
            Req::Hang { code } => self.up(|l| l.calls.retain(|c| c.id != id || c.code != code)),
            Req::No { code } => {
                if self.open.get(&code).is_some_and(|t| t == id) {
                    self.open.remove(&code);
                    self.up(|l| {
                        l.sent.insert(id.into(), Sent::No);
                        l.news.push(format!("{name} can't join right now"));
                    });
                }
            }
            Req::Bye => self.up(|l| {
                l.friends.retain(|f| f.id != id);
                l.calls.retain(|c| c.id != id);
            }),
            _ => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friend_codes() {
        let id = word(SecretKey::from_bytes(&[7; 32]).public());
        let w = tag(&id);
        let s = spell(&w);
        assert_eq!((s.len(), tag(&id)), (15, w), "{s}");
        for t in [s.clone(), s.to_lowercase().replace('-', " "), format!("\"{}\"\n", s.replace('-', ""))] {
            assert_eq!(parse(&t), Some(Tag::Short(w)), "{t}");
            assert_eq!(net::read(&t), Some(Code::Friend), "{t}");
        }
        assert_eq!(parse(&long(&id)), Some(Tag::Long(id)));
        assert!(["PAL-K7Q-2MX-4T", "DUOBUG-J38WQ-EHH2", "K7Q-2MX-4TB", "cdf-abc"].iter().all(|s| parse(s).is_none()));
        assert_ne!(sign(&w).public(), sign(b"K7Q2MX4TB").public());
    }
}
