//! Debugs a program on the JVM (Java, Kotlin or Scala) through JDWP, with no download:
//! the IDE listens, and the program's JVM, started with the `jdwp` agent, connects to it
//! and waits until the breakpoints are set.
//!
//! Breakpoints are by file and line. A class's file is known by its package and the
//! source file name the compiler records, so Kotlin's `MainKt`, Scala's `Main$` and
//! every inner class or lambda of a file are found the same way.

use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use daedalus_ui::platform::ext::{Breakpoint, DebugCommand, DebugEvent, Debugger, Frame, Step, Value};

use crate::jdwp::{
    self, ABSENT_INFORMATION, In, Location, Out, Packet, Raw, SUSPEND_ALL, SUSPEND_THREAD, Sizes, cmd, event,
};

/// How long a build may take before the debugger stops waiting for the program.
const BUILD_LIMIT: Duration = Duration::from_secs(30 * 60);

/// Never stepped into: the JDK and the languages' own libraries.
const NOT_MINE: &[&str] = &[
    "java.*",
    "javax.*",
    "jdk.*",
    "sun.*",
    "com.sun.*",
    "kotlin.*",
    "scala.*",
];

/// The most values shown under one object or array.
const MOST: usize = 200;

/// A debugger waiting for one program.
pub struct Jvm {
    listener: Mutex<Option<TcpListener>>,
    root: PathBuf,
}

impl Jvm {
    /// Listens on a free port of this computer only; the agent option tells the JVM to
    /// connect there and wait.
    pub fn listen(root: &Path) -> Result<(Self, String), String> {
        let l = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("The debugger could not listen: {e}"))?;
        let port = l.local_addr().map_err(|e| e.to_string())?.port();
        let agent = format!("-agentlib:jdwp=transport=dt_socket,server=n,suspend=y,address=127.0.0.1:{port}");
        Ok((
            Self {
                listener: Mutex::new(Some(l)),
                root: root.to_path_buf(),
            },
            agent,
        ))
    }
}

/// With DAEDALUS_JDWP_TRACE set, what passes is written to stderr.
fn trace(what: impl FnOnce() -> String) {
    if std::env::var_os("DAEDALUS_JDWP_TRACE").is_some() {
        eprintln!("jdwp {:?}: {}", std::thread::current().id(), what());
    }
}

enum Msg {
    Packet(Packet),
    Command(DebugCommand),
    Closed,
}

impl Debugger for Jvm {
    fn run(
        &self,
        breakpoints: Vec<Breakpoint>,
        output: Receiver<String>,
        commands: Receiver<DebugCommand>,
        events: Box<dyn Fn(DebugEvent) + Send>,
    ) {
        let listener = self.listener.lock().ok().and_then(|mut l| l.take());
        let Some(listener) = listener else {
            return events(DebugEvent::Failed("This debugger was used already.".into()));
        };
        let stream = match accept(&listener, &output) {
            Ok(s) => s,
            Err(e) => return events(DebugEvent::Failed(e)),
        };
        drop(listener);
        let (tx, rx) = channel();
        let Ok(mut reading) = stream.try_clone() else {
            return events(DebugEvent::Failed("The program could not be reached.".into()));
        };
        let packets = tx.clone();
        std::thread::spawn(move || {
            while let Some(p) = jdwp::read_packet(&mut reading) {
                if packets.send(Msg::Packet(p)).is_err() {
                    return;
                }
            }
            packets.send(Msg::Closed).ok();
        });
        std::thread::spawn(move || {
            for c in commands {
                if tx.send(Msg::Command(c)).is_err() {
                    return;
                }
            }
        });
        let mut s = Session {
            stream,
            rx,
            pending: VecDeque::new(),
            next: 1,
            sizes: Sizes::default(),
            root: self.root.clone(),
            events,
            breakpoints: Vec::new(),
            wanted: Vec::new(),
            placed: Vec::new(),
            prepares: HashMap::new(),
            classes: HashMap::new(),
            step: None,
            thread: None,
            frames: Vec::new(),
            ended: false,
        };
        s.start(breakpoints);
        (s.events)(DebugEvent::Ended);
    }
}

/// Waits for the program's JVM, while the build before it runs; gives up when the
/// program ended without coming (a build that failed).
fn accept(listener: &TcpListener, output: &Receiver<String>) -> Result<TcpStream, String> {
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let started = Instant::now();
    loop {
        match listener.accept() {
            Ok((mut s, _)) => {
                s.set_nonblocking(false).map_err(|e| e.to_string())?;
                s.set_nodelay(true).ok();
                // The debugger speaks first; the JVM says the same back.
                s.write_all(jdwp::HANDSHAKE).map_err(|e| e.to_string())?;
                let mut back = [0u8; 14];
                s.set_read_timeout(Some(Duration::from_secs(10))).ok();
                s.read_exact(&mut back)
                    .map_err(|e| format!("The program did not answer: {e}"))?;
                s.set_read_timeout(None).ok();
                if back != jdwp::HANDSHAKE {
                    return Err("Something other than a JVM answered the debugger.".into());
                }
                return Ok(s);
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => return Err(format!("The debugger could not listen: {e}")),
        }
        loop {
            match output.try_recv() {
                Ok(_) => {}
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    return Err("The program ended before the debugger reached it. See the output.".into());
                }
            }
        }
        if started.elapsed() > BUILD_LIMIT {
            return Err("The program did not start within half an hour.".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

struct Class {
    signature: String,
    source: Option<Option<String>>,
    methods: Option<Vec<Method>>,
}

struct Method {
    id: u64,
    name: String,
    /// Bytecode index and line, in order of index.
    /// Asked for only when needed: a deep stack has many classes of many methods.
    lines: Option<Vec<(u64, i32)>>,
    variables: Option<Vec<Variable>>,
}

struct Variable {
    start: u64,
    length: u64,
    name: String,
    signature: String,
    slot: i32,
}

struct Session {
    stream: TcpStream,
    rx: Receiver<Msg>,
    /// What came while waiting for a reply.
    pending: VecDeque<Msg>,
    next: u32,
    sizes: Sizes,
    root: PathBuf,
    events: Box<dyn Fn(DebugEvent) + Send>,
    breakpoints: Vec<Breakpoint>,
    /// Each breakpoint's package and file name, read once.
    wanted: Vec<Wanted>,
    /// Breakpoint requests set in the JVM, and the breakpoint each stands for.
    placed: Vec<(i32, usize)>,
    /// Class-prepare requests, by the pattern they watch.
    prepares: HashMap<String, i32>,
    classes: HashMap<u64, Class>,
    step: Option<i32>,
    /// While paused: the thread, and its frames with their places.
    thread: Option<u64>,
    frames: Vec<(u64, Location)>,
    ended: bool,
}

/// A breakpoint's file by the parts a class file records: its package folder and name.
struct Wanted {
    package: String,
    file: String,
}

fn wanted(b: &Breakpoint) -> Wanted {
    let text = std::fs::read_to_string(&b.file).unwrap_or_default();
    Wanted {
        package: package_of(&text).replace('.', "/"),
        file: b
            .file
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default(),
    }
}

/// The `package` a Java, Kotlin or Scala file declares, or "".
pub fn package_of(text: &str) -> String {
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("package ") {
            return rest.trim().trim_end_matches(';').trim().to_string();
        }
        let code =
            !(t.is_empty() || t.starts_with("//") || t.starts_with("/*") || t.starts_with('*') || t.starts_with('@'));
        if code {
            break;
        }
    }
    String::new()
}

/// The package folder of a class signature: `Lorg/example/Main$1;` → `org/example`.
fn package_dir(signature: &str) -> &str {
    let inner = signature.trim_start_matches('L').trim_end_matches(';');
    inner.rsplit_once('/').map_or("", |(p, _)| p)
}

impl Session {
    fn out(&self) -> Out {
        Out::new(self.sizes)
    }

    /// Sends a command and waits for its reply; what else comes meanwhile waits its turn.
    fn call(&mut self, command: (u8, u8), out: Out) -> Result<Vec<u8>, u16> {
        let id = self.next;
        self.next = self.next.wrapping_add(1);
        trace(|| format!("> {command:?} #{id}"));
        if jdwp::write_command(&mut self.stream, id, command, &out.bytes).is_err() {
            self.ended = true;
            return Err(u16::MAX);
        }
        loop {
            match self.rx.recv() {
                Ok(Msg::Packet(Packet::Reply { id: got, error, data })) if got == id => {
                    trace(|| format!("< #{id} error {error}, {} bytes", data.len()));
                    return if error == 0 { Ok(data) } else { Err(error) };
                }
                Ok(Msg::Packet(Packet::Reply { .. })) => {}
                Ok(Msg::Closed) | Err(_) => {
                    self.ended = true;
                    self.pending.push_back(Msg::Closed);
                    return Err(u16::MAX);
                }
                Ok(m) => self.pending.push_back(m),
            }
        }
    }

    fn start(&mut self, breakpoints: Vec<Breakpoint>) {
        if let Ok(d) = self.call(cmd::ID_SIZES, self.out()) {
            let mut i = In::new(&d, self.sizes);
            let n = |v: i32| (v.clamp(1, 8)) as usize;
            self.sizes = Sizes {
                field: n(i.i32()),
                method: n(i.i32()),
                object: n(i.i32()),
                reference: n(i.i32()),
                frame: n(i.i32()),
            };
        }
        self.set_breakpoints(breakpoints);
        // The JVM waits from its start: now it may run.
        if self.call(cmd::RESUME, self.out()).is_err() {
            return (self.events)(DebugEvent::Failed("The program stopped before it ran.".into()));
        }
        (self.events)(DebugEvent::Ready);
        while !self.ended {
            let m = match self.pending.pop_front() {
                Some(m) => m,
                None => match self.rx.recv() {
                    Ok(m) => m,
                    Err(_) => break,
                },
            };
            match m {
                Msg::Closed => break,
                Msg::Command(c) => self.command(c),
                Msg::Packet(Packet::Command { set, command, data }) if (set, command) == cmd::COMPOSITE => {
                    self.composite(&data);
                }
                Msg::Packet(_) => {}
            }
        }
    }

    // ---- breakpoints ----------------------------------------------------------------------

    fn set_breakpoints(&mut self, all: Vec<Breakpoint>) {
        for (id, _) in std::mem::take(&mut self.placed) {
            let out = self.out().u8(event::BREAKPOINT).i32(id);
            self.call(cmd::EVENT_CLEAR, out).ok();
        }
        self.breakpoints = all;
        self.wanted = self.breakpoints.iter().map(wanted).collect();
        let wanted: Vec<(String, String)> = self
            .wanted
            .iter()
            .map(|w| (w.package.clone(), w.file.clone()))
            .collect();
        // Classes still to come are told of as they load…
        for (package, _) in &wanted {
            let pattern = if package.is_empty() {
                "*".to_string()
            } else {
                format!("{}.*", package.replace('/', "."))
            };
            if !self.prepares.contains_key(&pattern) {
                let out = self
                    .out()
                    .u8(event::CLASS_PREPARE)
                    .u8(SUSPEND_THREAD)
                    .i32(1)
                    .u8(5)
                    .str(&pattern);
                if let Ok(d) = self.call(cmd::EVENT_SET, out) {
                    let id = In::new(&d, self.sizes).i32();
                    self.prepares.insert(pattern, id);
                }
            }
        }
        // …and those loaded already are looked through now.
        if wanted.is_empty() {
            return;
        }
        let Ok(d) = self.call(cmd::ALL_CLASSES, self.out()) else {
            return;
        };
        let mut i = In::new(&d, self.sizes);
        let n = i.count();
        for _ in 0..n {
            let _tag = i.u8();
            let id = i.reference();
            let signature = i.str();
            let _status = i.i32();
            if wanted.iter().any(|(p, _)| package_dir(&signature) == p) {
                self.classes.entry(id).or_insert(Class {
                    signature,
                    source: None,
                    methods: None,
                });
            }
        }
        let ids: Vec<u64> = self.classes.keys().copied().collect();
        for id in ids {
            self.place_in(id);
        }
    }

    /// Sets the breakpoints that fall in this class.
    fn place_in(&mut self, class: u64) {
        // By package first: that needs no question to the JVM.
        let Some(signature) = self.classes.get(&class).map(|c| c.signature.clone()) else {
            return;
        };
        if !self.wanted.iter().any(|w| w.package == package_dir(&signature)) {
            return;
        }
        let Some(source) = self.source(class) else { return };
        let Some(c) = self.classes.get(&class) else { return };
        let package = package_dir(&c.signature).to_string();
        let mine: Vec<(usize, i32)> = self
            .breakpoints
            .iter()
            .zip(&self.wanted)
            .enumerate()
            .filter(|(_, (_, w))| w.file == source && w.package == package)
            .map(|(n, (b, _))| (n, b.line as i32 + 1))
            .collect();
        if mine.is_empty() {
            return;
        }
        self.methods(class);
        let ids: Vec<u64> = self
            .classes
            .get(&class)
            .and_then(|c| c.methods.as_ref())
            .map_or(Vec::new(), |m| m.iter().map(|m| m.id).collect());
        for id in ids {
            self.lines(class, id);
        }
        let mut places = Vec::new();
        if let Some(methods) = self.classes.get(&class).and_then(|c| c.methods.as_ref()) {
            for (n, line) in &mine {
                let mut here: Vec<(&Method, u64)> = methods
                    .iter()
                    .filter_map(|m| {
                        let first = m
                            .lines
                            .iter()
                            .flatten()
                            .filter(|(_, l)| l == line)
                            .map(|(i, _)| *i)
                            .min()?;
                        Some((m, first))
                    })
                    .collect();
                // A line in a method is not also stopped at in the code that sets up the
                // class or object (Scala puts an object's lines in its `<clinit>`).
                let setup = |m: &Method| m.name == "<init>" || m.name == "<clinit>";
                if here.iter().any(|(m, _)| !setup(m)) {
                    here.retain(|(m, _)| !setup(m));
                }
                for (m, index) in here {
                    places.push((
                        *n,
                        Location {
                            tag: 1,
                            class,
                            method: m.id,
                            index,
                        },
                    ));
                }
            }
        }
        for (n, at) in places {
            let out = self
                .out()
                .u8(event::BREAKPOINT)
                .u8(SUSPEND_ALL)
                .i32(1)
                .u8(7)
                .location(&at);
            if let Ok(d) = self.call(cmd::EVENT_SET, out) {
                let id = In::new(&d, self.sizes).i32();
                self.placed.push((id, n));
            }
        }
    }

    // ---- what the JVM tells -----------------------------------------------------------------

    fn composite(&mut self, data: &[u8]) {
        let mut i = In::new(data, self.sizes);
        let policy = i.u8();
        let n = i.count();
        let mut hits: Vec<(u8, i32, u64)> = Vec::new();
        let mut prepared: Option<u64> = None;
        for _ in 0..n {
            let kind = i.u8();
            let request = i.i32();
            trace(|| format!("event {kind} for request {request}, policy {policy}"));
            match kind {
                event::VM_START | event::THREAD_START | event::THREAD_DEATH => {
                    i.object();
                }
                event::SINGLE_STEP | event::BREAKPOINT => {
                    let thread = i.object();
                    i.location();
                    hits.push((kind, request, thread));
                }
                event::EXCEPTION => {
                    let thread = i.object();
                    i.location();
                    i.tagged();
                    i.location();
                    hits.push((kind, request, thread));
                }
                event::CLASS_PREPARE => {
                    let thread = i.object();
                    let _tag = i.u8();
                    let class = i.reference();
                    let signature = i.str();
                    let _status = i.i32();
                    self.classes.entry(class).or_insert(Class {
                        signature,
                        source: None,
                        methods: None,
                    });
                    self.place_in(class);
                    prepared = Some(thread);
                }
                event::CLASS_UNLOAD => {
                    i.str();
                }
                event::VM_DEATH | event::VM_DISCONNECTED => {
                    self.ended = true;
                    return;
                }
                _ => return,
            }
        }
        if hits.is_empty() {
            // Only classes loaded: the thread that loaded them goes on.
            match (policy, prepared) {
                (SUSPEND_THREAD, Some(t)) => drop(self.call(cmd::THREAD_RESUME, self.out().object(t))),
                (SUSPEND_ALL, _) => drop(self.call(cmd::RESUME, self.out())),
                _ => {}
            }
            return;
        }
        let thread = hits[0].2;
        let stepped = hits.iter().any(|h| h.0 == event::SINGLE_STEP);
        if stepped && let Some(id) = self.step.take() {
            let out = self.out().u8(event::SINGLE_STEP).i32(id);
            self.call(cmd::EVENT_CLEAR, out).ok();
        }
        self.load_frames(thread);
        if !stepped {
            // A breakpoint with a condition stops only when it holds.
            let conditions: Vec<String> = hits
                .iter()
                .filter_map(|(_, r, _)| self.placed.iter().find(|(id, _)| id == r))
                .map(|(_, n)| self.breakpoints[*n].condition.trim().to_string())
                .collect();
            let unless = !conditions.is_empty() && conditions.iter().all(|c| !c.is_empty());
            if unless
                && conditions
                    .iter()
                    .all(|c| matches!(self.evaluate(0, c), Ok(v) if v.text == "false"))
            {
                self.frames.clear();
                self.call(cmd::RESUME, self.out()).ok();
                return;
            }
        }
        let reason = if stepped {
            "Step"
        } else if hits.iter().any(|h| h.0 == event::EXCEPTION) {
            "Exception"
        } else {
            "Breakpoint"
        };
        self.paused(reason);
    }

    fn load_frames(&mut self, thread: u64) {
        self.thread = Some(thread);
        self.frames.clear();
        let out = self.out().object(thread).i32(0).i32(-1);
        let Ok(d) = self.call(cmd::FRAMES, out) else { return };
        let mut i = In::new(&d, self.sizes);
        let n = i.count();
        for _ in 0..n.min(100) {
            let id = i.frame();
            let at = i.location();
            self.frames.push((id, at));
        }
    }

    fn paused(&mut self, reason: &str) {
        let places: Vec<Location> = self.frames.iter().map(|(_, l)| *l).collect();
        let frames = places
            .iter()
            .enumerate()
            .map(|(n, at)| {
                let (name, file, line) = self.describe(at);
                Frame {
                    name,
                    file,
                    line,
                    scopes: vec![Value {
                        name: "Variables".into(),
                        reference: Some(format!("f{n}")),
                        ..Value::default()
                    }],
                }
            })
            .collect();
        (self.events)(DebugEvent::Paused {
            reason: reason.into(),
            frames,
        });
    }

    // ---- classes, methods, lines -------------------------------------------------------------

    fn class(&mut self, id: u64) -> Option<&mut Class> {
        if !self.classes.contains_key(&id) {
            let d = self.call(cmd::SIGNATURE, self.out().reference(id)).ok()?;
            let signature = In::new(&d, self.sizes).str();
            self.classes.insert(
                id,
                Class {
                    signature,
                    source: None,
                    methods: None,
                },
            );
        }
        self.classes.get_mut(&id)
    }

    fn source(&mut self, class: u64) -> Option<String> {
        if let Some(known) = self.class(class)?.source.clone() {
            return known;
        }
        let found = self
            .call(cmd::SOURCE_FILE, self.out().reference(class))
            .ok()
            .map(|d| In::new(&d, self.sizes).str());
        self.class(class)?.source = Some(found.clone());
        found
    }

    fn methods(&mut self, class: u64) {
        if self.class(class).is_none_or(|c| c.methods.is_some()) {
            return;
        }
        let mut methods = Vec::new();
        if let Ok(d) = self.call(cmd::METHODS, self.out().reference(class)) {
            let mut i = In::new(&d, self.sizes);
            let n = i.count();
            let mut found = Vec::new();
            for _ in 0..n {
                let id = i.method();
                let name = i.str();
                let _signature = i.str();
                let _modifiers = i.i32();
                found.push((id, name));
            }
            for (id, name) in found {
                methods.push(Method {
                    id,
                    name,
                    lines: None,
                    variables: None,
                });
            }
        }
        if let Some(c) = self.classes.get_mut(&class) {
            c.methods = Some(methods);
        }
    }

    /// A method's lines, by bytecode index.
    fn lines(&mut self, class: u64, method: u64) -> Vec<(u64, i32)> {
        self.methods(class);
        let find = |s: &mut Self| {
            s.classes
                .get_mut(&class)
                .and_then(|c| c.methods.as_mut())
                .and_then(|m| m.iter_mut().find(|m| m.id == method))
                .map(|m| m.lines.clone())
        };
        match find(self) {
            None => return Vec::new(),
            Some(Some(known)) => return known,
            Some(None) => {}
        }
        let mut lines = Vec::new();
        if let Ok(d) = self.call(cmd::LINE_TABLE, self.out().reference(class).method(method)) {
            let mut i = In::new(&d, self.sizes);
            let _start = i.u64();
            let _end = i.u64();
            let n = i.count();
            for _ in 0..n {
                let index = i.u64();
                let line = i.i32();
                lines.push((index, line));
            }
            lines.sort_unstable();
        }
        if let Some(m) = self
            .classes
            .get_mut(&class)
            .and_then(|c| c.methods.as_mut())
            .and_then(|m| m.iter_mut().find(|m| m.id == method))
        {
            m.lines = Some(lines.clone());
        }
        lines
    }

    /// A frame's name (`Cart.total`), file and line (from 0).
    fn describe(&mut self, at: &Location) -> (String, Option<PathBuf>, usize) {
        let lines = self.lines(at.class, at.method);
        let source = self.source(at.class);
        let Some(c) = self.classes.get(&at.class) else {
            return ("?".into(), None, 0);
        };
        // A class the JVM made (`LambdaForm$MH/0x00007c59…`) is named by what it is.
        let cut = ["/0x", ".0x"]
            .iter()
            .filter_map(|p| c.signature.find(p))
            .min()
            .unwrap_or(c.signature.len());
        let made = &c.signature[..cut];
        let class = jdwp::class_name(made.trim_end_matches(';'));
        let simple = class.rsplit('.').next().unwrap_or(&class).to_string();
        let package = package_dir(&c.signature).to_string();
        let method = c.methods.iter().flatten().find(|m| m.id == at.method);
        let name = method.map_or("?", |m| m.name.as_str());
        let line = lines
            .iter()
            .rev()
            .find(|(i, _)| *i <= at.index)
            .map_or(0, |(_, l)| (*l).max(1) as usize - 1);
        let file = source.and_then(|s| self.file_of(&package, &s));
        (format!("{simple}.{name}"), file, line)
    }

    /// A class's source file: one with a breakpoint, or found in the project's sources.
    fn file_of(&self, package: &str, source: &str) -> Option<PathBuf> {
        self.breakpoints
            .iter()
            .zip(&self.wanted)
            .find(|(_, w)| w.file == source && w.package == package)
            .map(|(b, _)| b.file.clone())
            .or_else(|| crate::testing::source_in(&self.root, package, source))
    }

    // ---- values ---------------------------------------------------------------------------------

    /// The variables a frame can see now, `this` first.
    fn locals(&mut self, frame: usize) -> Vec<(String, Raw, String)> {
        let (Some(thread), Some(&(frame_id, at))) = (self.thread, self.frames.get(frame)) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Ok(d) = self.call(cmd::THIS_OBJECT, self.out().object(thread).frame(frame_id)) {
            let this = In::new(&d, self.sizes).tagged();
            if this.bits != 0 {
                out.push(("this".to_string(), this, String::new()));
            }
        }
        self.methods(at.class);
        let known = self
            .classes
            .get(&at.class)
            .and_then(|c| c.methods.as_ref())
            .and_then(|m| m.iter().find(|m| m.id == at.method))
            .is_some_and(|m| m.variables.is_some());
        if !known {
            let mut variables = Vec::new();
            match self.call(cmd::VARIABLE_TABLE, self.out().reference(at.class).method(at.method)) {
                Ok(d) => {
                    let mut i = In::new(&d, self.sizes);
                    let _arguments = i.i32();
                    let n = i.count();
                    for _ in 0..n {
                        variables.push(Variable {
                            start: i.u64(),
                            name: i.str(),
                            signature: i.str(),
                            length: u64::from(i.i32().max(0) as u32),
                            slot: i.i32(),
                        });
                    }
                }
                Err(ABSENT_INFORMATION) => {}
                Err(_) => return out,
            }
            if let Some(m) = self
                .classes
                .get_mut(&at.class)
                .and_then(|c| c.methods.as_mut())
                .and_then(|m| m.iter_mut().find(|m| m.id == at.method))
            {
                m.variables = Some(variables);
            }
        }
        let visible: Vec<(String, i32, String)> = self
            .classes
            .get(&at.class)
            .and_then(|c| c.methods.as_ref())
            .and_then(|m| m.iter().find(|m| m.id == at.method))
            .and_then(|m| m.variables.as_ref())
            .map(|vars| {
                vars.iter()
                    .filter(|v| v.start <= at.index && at.index < v.start + v.length)
                    // `this` is shown already, from the frame itself.
                    .filter(|v| v.name != "this" && !v.name.starts_with('$') && !v.name.starts_with("this$"))
                    .map(|v| (v.name.clone(), v.slot, v.signature.clone()))
                    .collect()
            })
            .unwrap_or_default();
        if visible.is_empty() {
            return out;
        }
        let mut ask = self.out().object(thread).frame(frame_id).i32(visible.len() as i32);
        for (_, slot, signature) in &visible {
            ask = ask.i32(*slot).u8(signature.bytes().next().unwrap_or(b'L'));
        }
        if let Ok(d) = self.call(cmd::FRAME_VALUES, ask) {
            let mut i = In::new(&d, self.sizes);
            let n = i.count();
            for (name, _, signature) in visible.into_iter().take(n) {
                out.push((name, i.tagged(), signature));
            }
        }
        out
    }

    fn type_of(&mut self, object: u64) -> Option<(u8, u64, String)> {
        let d = self.call(cmd::OBJECT_TYPE, self.out().object(object)).ok()?;
        let mut i = In::new(&d, self.sizes);
        let tag = i.u8();
        let class = i.reference();
        let signature = self.class(class)?.signature.clone();
        Some((tag, class, signature))
    }

    /// An object's fields, its classes' and theirs above, without the static ones.
    fn fields(&mut self, object: u64) -> Vec<(String, Raw)> {
        let Some((_, mut class, _)) = self.type_of(object) else {
            return Vec::new();
        };
        let mut ids: Vec<(u64, String)> = Vec::new();
        for _ in 0..16 {
            if class == 0 {
                break;
            }
            let signature = self.class(class).map(|c| c.signature.clone()).unwrap_or_default();
            if signature == "Ljava/lang/Object;" {
                break;
            }
            let mut own = Vec::new();
            if let Ok(d) = self.call(cmd::FIELDS, self.out().reference(class)) {
                let mut i = In::new(&d, self.sizes);
                let n = i.count();
                for _ in 0..n {
                    let id = i.field();
                    let name = i.str();
                    let _signature = i.str();
                    let modifiers = i.i32();
                    // Not static, not made up by the compiler.
                    if modifiers & 0x0008 == 0 && modifiers & 0x1000 == 0 {
                        own.push((id, name));
                    }
                }
            }
            own.extend(ids);
            ids = own;
            class = self
                .call(cmd::SUPERCLASS, self.out().reference(class))
                .map_or(0, |d| In::new(&d, self.sizes).reference());
        }
        ids.truncate(MOST);
        if ids.is_empty() {
            return Vec::new();
        }
        let mut ask = self.out().object(object).i32(ids.len() as i32);
        for (id, _) in &ids {
            ask = ask.field(*id);
        }
        let Ok(d) = self.call(cmd::OBJECT_VALUES, ask) else {
            return Vec::new();
        };
        let mut i = In::new(&d, self.sizes);
        let n = i.count();
        ids.into_iter().take(n).map(|(_, name)| (name, i.tagged())).collect()
    }

    fn array_length(&mut self, array: u64) -> usize {
        self.call(cmd::ARRAY_LENGTH, self.out().object(array))
            .map_or(0, |d| In::new(&d, self.sizes).i32().max(0) as usize)
    }

    fn elements(&mut self, array: u64) -> Vec<(String, Raw)> {
        let n = self.array_length(array).min(MOST);
        if n == 0 {
            return Vec::new();
        }
        let ask = self.out().object(array).i32(0).i32(n as i32);
        let Ok(d) = self.call(cmd::ARRAY_VALUES, ask) else {
            return Vec::new();
        };
        let mut i = In::new(&d, self.sizes);
        let tag = i.u8();
        let count = i.count();
        let primitive = !Raw { tag, bits: 0 }.is_object();
        (0..count.min(n))
            .map(|k| (format!("[{k}]"), if primitive { i.value(tag) } else { i.tagged() }))
            .collect()
    }

    fn string(&mut self, object: u64) -> String {
        self.call(cmd::STRING_VALUE, self.out().object(object))
            .map(|d| In::new(&d, self.sizes).str())
            .unwrap_or_default()
    }

    /// A value as the Variables list shows it.
    fn show(&mut self, name: &str, raw: Raw) -> Value {
        let v = |text: String, kind: &str| Value {
            name: name.into(),
            text,
            kind: kind.into(),
            reference: None,
        };
        match raw.tag {
            b'Z' => v((raw.bits != 0).to_string(), "boolean"),
            b'B' => v((raw.bits as u8 as i8).to_string(), "number"),
            b'S' => v((raw.bits as u16 as i16).to_string(), "number"),
            b'I' => v((raw.bits as u32 as i32).to_string(), "number"),
            b'J' => v((raw.bits as i64).to_string(), "number"),
            b'F' => v(f32::from_bits(raw.bits as u32).to_string(), "number"),
            b'D' => v(f64::from_bits(raw.bits).to_string(), "number"),
            b'C' => v(
                format!("'{}'", char::from_u32(raw.bits as u32).unwrap_or('?')),
                "string",
            ),
            b'V' => v("void".into(), ""),
            _ if raw.bits == 0 => v("null".into(), ""),
            b's' => {
                let s = self.string(raw.bits);
                v(format!("{s:?}"), "string")
            }
            b'[' => {
                let n = self.array_length(raw.bits);
                let kind = self
                    .type_of(raw.bits)
                    .map(|t| jdwp::type_name(&t.2))
                    .unwrap_or_default();
                let shown = kind
                    .strip_suffix("[]")
                    .map_or(format!("[{n}]"), |k| format!("{k}[{n}]"));
                Value {
                    reference: (n > 0).then(|| format!("a{}", raw.bits)),
                    ..v(shown, "")
                }
            }
            _ => {
                let signature = self.type_of(raw.bits).map(|t| t.2).unwrap_or_default();
                // A boxed number shows as the number.
                const BOXES: &[&str] = &[
                    "Ljava/lang/Integer;",
                    "Ljava/lang/Long;",
                    "Ljava/lang/Short;",
                    "Ljava/lang/Byte;",
                    "Ljava/lang/Double;",
                    "Ljava/lang/Float;",
                    "Ljava/lang/Boolean;",
                    "Ljava/lang/Character;",
                ];
                if BOXES.contains(&signature.as_str())
                    && let Some((_, inner)) = self.fields(raw.bits).into_iter().find(|(n, _)| n == "value")
                {
                    return self.show(name, inner);
                }
                Value {
                    reference: Some(format!("o{}", raw.bits)),
                    ..v(format!("{{{}}}", jdwp::type_name(&signature)), "")
                }
            }
        }
    }

    fn children(&mut self, reference: &str) -> Vec<Value> {
        let raw: Vec<(String, Raw)> = if let Some(f) = reference.strip_prefix('f') {
            let n = f.parse().unwrap_or(usize::MAX);
            self.locals(n).into_iter().map(|(n, r, _)| (n, r)).collect()
        } else if let Some(o) = reference.strip_prefix('o') {
            self.fields(o.parse().unwrap_or(0))
        } else if let Some(a) = reference.strip_prefix('a') {
            self.elements(a.parse().unwrap_or(0))
        } else {
            Vec::new()
        };
        raw.into_iter().map(|(n, r)| self.show(&n, r)).collect()
    }

    // ---- expressions: names, fields and comparisons --------------------------------------------

    /// `cart.total`, `items.length`, or one of them compared (`==`, `!=`, `<`, `<=`, `>`,
    /// `>=`) with another or with a number, a string, `true`, `false` or `null`.
    fn evaluate(&mut self, frame: usize, text: &str) -> Result<Value, String> {
        let text = text.trim();
        for op in ["==", "!=", "<=", ">=", "<", ">"] {
            if let Some((left, right)) = split_outside_quotes(text, op) {
                let a = self.operand(frame, left.trim())?;
                let b = self.operand(frame, right.trim())?;
                let holds = compare(&a, &b, op)?;
                return Ok(Value {
                    name: text.into(),
                    text: holds.to_string(),
                    kind: "boolean".into(),
                    reference: None,
                });
            }
        }
        let raw = self.path(frame, text)?;
        Ok(self.show(text, raw))
    }

    fn path(&mut self, frame: usize, text: &str) -> Result<Raw, String> {
        let parts: Vec<&str> = text.split('.').map(str::trim).collect();
        if parts
            .iter()
            .any(|p| p.is_empty() || !p.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$'))
        {
            return Err(format!(
                "“{text}” cannot be worked out here: names, their fields and comparisons only."
            ));
        }
        let locals = self.locals(frame);
        let first = parts[0];
        let mut now = match locals.iter().find(|(n, _, _)| n == first) {
            Some((_, r, _)) => *r,
            None => {
                // A field of `this`, as code names it without `this.`.
                let this = locals.iter().find(|(n, _, _)| n == "this").map(|(_, r, _)| r.bits);
                let field = this.and_then(|t| self.fields(t).into_iter().find(|(n, _)| n == first));
                field
                    .map(|(_, r)| r)
                    .ok_or_else(|| format!("There is no “{first}” here."))?
            }
        };
        for part in &parts[1..] {
            if now.bits == 0 || !now.is_object() {
                return Err(format!("“{text}”: there is nothing to look into before “{part}”."));
            }
            if now.tag == b'[' && *part == "length" {
                now = Raw {
                    tag: b'I',
                    bits: self.array_length(now.bits) as u64,
                };
                continue;
            }
            now = self
                .fields(now.bits)
                .into_iter()
                .find(|(n, _)| n == part)
                .map(|(_, r)| r)
                .ok_or_else(|| format!("“{text}”: there is no field “{part}”."))?;
        }
        Ok(now)
    }

    fn operand(&mut self, frame: usize, text: &str) -> Result<Operand, String> {
        if let Some(s) = text.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
            return Ok(Operand::Text(s.to_string()));
        }
        match text {
            "true" => return Ok(Operand::Number(1.0)),
            "false" => return Ok(Operand::Number(0.0)),
            "null" => return Ok(Operand::Object(0)),
            _ => {}
        }
        let plain = text.trim_end_matches(['L', 'l', 'f', 'F', 'd', 'D']);
        if let Ok(n) = plain.parse::<f64>() {
            return Ok(Operand::Number(n));
        }
        let raw = self.path(frame, text)?;
        Ok(match raw.tag {
            b'Z' | b'B' | b'S' | b'I' | b'J' | b'F' | b'D' | b'C' => Operand::Number(number(raw)),
            b's' if raw.bits != 0 => Operand::Text(self.string(raw.bits)),
            _ => {
                // A boxed number compares as the number.
                match self.show("", raw).text.parse::<f64>() {
                    Ok(n) if raw.bits != 0 => Operand::Number(n),
                    _ => Operand::Object(raw.bits),
                }
            }
        })
    }

    // ---- what the person asks ---------------------------------------------------------------

    fn command(&mut self, c: DebugCommand) {
        match c {
            DebugCommand::Breakpoints(b) => self.set_breakpoints(b),
            DebugCommand::Resume => {
                self.frames.clear();
                self.call(cmd::RESUME, self.out()).ok();
                (self.events)(DebugEvent::Resumed);
            }
            DebugCommand::Pause => {
                if self.call(cmd::SUSPEND, self.out()).is_err() {
                    return;
                }
                let thread = self.thread.or_else(|| self.main_thread());
                if let Some(t) = thread {
                    self.load_frames(t);
                    self.paused("Paused");
                }
            }
            DebugCommand::Step(s) => {
                let Some(thread) = self.thread else { return };
                let depth = match s {
                    Step::Into => 0,
                    Step::Over => 1,
                    Step::Out => 2,
                };
                let mut out = self
                    .out()
                    .u8(event::SINGLE_STEP)
                    .u8(SUSPEND_ALL)
                    .i32(2 + NOT_MINE.len() as i32)
                    .u8(10)
                    .object(thread)
                    .i32(1)
                    .i32(depth)
                    .u8(1)
                    .i32(1);
                for p in NOT_MINE {
                    out = out.u8(6).str(p);
                }
                if let Ok(d) = self.call(cmd::EVENT_SET, out) {
                    self.step = Some(In::new(&d, self.sizes).i32());
                }
                self.frames.clear();
                self.call(cmd::RESUME, self.out()).ok();
                (self.events)(DebugEvent::Resumed);
            }
            DebugCommand::Expand(reference) => {
                let values = self.children(&reference);
                (self.events)(DebugEvent::Children { reference, values });
            }
            DebugCommand::Evaluate { frame, text } => {
                let result = if self.frames.is_empty() {
                    Err("The program is running: pause it first.".into())
                } else {
                    self.evaluate(frame, &text)
                };
                (self.events)(DebugEvent::Evaluated { text, result });
            }
        }
    }

    /// The thread called `main`, or else the first.
    fn main_thread(&mut self) -> Option<u64> {
        let d = self.call(cmd::ALL_THREADS, self.out()).ok()?;
        let mut i = In::new(&d, self.sizes);
        let n = i.count();
        let threads: Vec<u64> = (0..n).map(|_| i.object()).collect();
        for t in &threads {
            if let Ok(d) = self.call(cmd::THREAD_NAME, self.out().object(*t))
                && In::new(&d, self.sizes).str() == "main"
            {
                return Some(*t);
            }
        }
        threads.first().copied()
    }
}

enum Operand {
    Number(f64),
    Text(String),
    Object(u64),
}

fn number(raw: Raw) -> f64 {
    match raw.tag {
        b'Z' | b'C' => raw.bits as f64,
        b'B' => f64::from(raw.bits as u8 as i8),
        b'S' => f64::from(raw.bits as u16 as i16),
        b'I' => f64::from(raw.bits as u32 as i32),
        b'J' => raw.bits as i64 as f64,
        b'F' => f64::from(f32::from_bits(raw.bits as u32)),
        b'D' => f64::from_bits(raw.bits),
        _ => 0.0,
    }
}

fn compare(a: &Operand, b: &Operand, op: &str) -> Result<bool, String> {
    use std::cmp::Ordering;
    let order = match (a, b) {
        (Operand::Number(x), Operand::Number(y)) => x.partial_cmp(y),
        (Operand::Text(x), Operand::Text(y)) => Some(x.cmp(y)),
        (Operand::Object(x), Operand::Object(y)) if matches!(op, "==" | "!=") => {
            Some(if x == y { Ordering::Equal } else { Ordering::Less })
        }
        // A string or number is never null.
        (Operand::Object(0), _) | (_, Operand::Object(0)) if matches!(op, "==" | "!=") => Some(Ordering::Less),
        _ => return Err("These two cannot be compared here.".into()),
    };
    let Some(o) = order else { return Ok(false) };
    Ok(match op {
        "==" => o == Ordering::Equal,
        "!=" => o != Ordering::Equal,
        "<" => o == Ordering::Less,
        "<=" => o != Ordering::Greater,
        ">" => o == Ordering::Greater,
        _ => o != Ordering::Less,
    })
}

/// Splits at the first `op` outside double quotes.
fn split_outside_quotes<'a>(text: &'a str, op: &str) -> Option<(&'a str, &'a str)> {
    let mut quoted = false;
    for (i, c) in text.char_indices() {
        if c == '"' {
            quoted = !quoted;
        } else if !quoted && text[i..].starts_with(op) {
            // `<` is not the start of `<=`, nor `=` of `==`.
            let rest = &text[i + op.len()..];
            if op.len() == 1 && rest.starts_with('=') {
                continue;
            }
            if (op == "<" || op == ">") && text[..i].ends_with(['<', '>', '=', '!']) {
                continue;
            }
            return Some((&text[..i], rest));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packages_are_read_as_each_language_writes_them() {
        assert_eq!(package_of("// c\npackage org.example;\nclass A {}"), "org.example");
        assert_eq!(
            package_of("/** Hello. */\npackage org.example\n\nfun main() {}"),
            "org.example"
        );
        assert_eq!(package_of("class A {}\npackage x;"), "");
        assert_eq!(package_dir("Lorg/example/Main$1;"), "org/example");
        assert_eq!(package_dir("LMain;"), "");
    }

    #[test]
    fn comparisons_split_where_they_are() {
        assert_eq!(split_outside_quotes("a <= 3", "<="), Some(("a ", " 3")));
        assert_eq!(split_outside_quotes("a <= 3", "<"), None);
        assert_eq!(split_outside_quotes(r#"name == "a<b""#, "<"), None);
        assert_eq!(split_outside_quotes(r#"name == "x""#, "=="), Some(("name ", r#" "x""#)));
        assert!(compare(&Operand::Number(899.0), &Operand::Number(900.0), "<").unwrap());
        assert!(compare(&Operand::Text("a".into()), &Operand::Text("a".into()), "==").unwrap());
        assert!(compare(&Operand::Object(5), &Operand::Object(0), "!=").unwrap());
        assert!(compare(&Operand::Text("a".into()), &Operand::Number(1.0), "<").is_err());
    }
}
