//! The Java Debug Wire Protocol, as much of it as the debugger uses: packets in and out
//! over the socket the program's JVM opens to the IDE.
//!
//! Every packet is a length, an id, flags, then either a command (set and number) or, for
//! a reply, an error code; numbers are big-endian, strings a length then UTF-8, and ids
//! as wide as the JVM says in IDSizes.

use std::io::{Read, Write};
use std::net::TcpStream;

pub const HANDSHAKE: &[u8] = b"JDWP-Handshake";

/// Command sets and commands.
pub mod cmd {
    pub const ID_SIZES: (u8, u8) = (1, 7);
    pub const ALL_CLASSES: (u8, u8) = (1, 3);
    pub const ALL_THREADS: (u8, u8) = (1, 4);
    pub const SUSPEND: (u8, u8) = (1, 8);
    pub const RESUME: (u8, u8) = (1, 9);
    pub const DISPOSE: (u8, u8) = (1, 6);
    pub const SIGNATURE: (u8, u8) = (2, 1);
    pub const FIELDS: (u8, u8) = (2, 4);
    pub const METHODS: (u8, u8) = (2, 5);
    pub const SOURCE_FILE: (u8, u8) = (2, 7);
    pub const SUPERCLASS: (u8, u8) = (3, 1);
    pub const LINE_TABLE: (u8, u8) = (6, 1);
    pub const VARIABLE_TABLE: (u8, u8) = (6, 2);
    pub const OBJECT_TYPE: (u8, u8) = (9, 1);
    pub const OBJECT_VALUES: (u8, u8) = (9, 2);
    pub const STRING_VALUE: (u8, u8) = (10, 1);
    pub const THREAD_NAME: (u8, u8) = (11, 1);
    pub const THREAD_RESUME: (u8, u8) = (11, 3);
    pub const FRAMES: (u8, u8) = (11, 6);
    pub const ARRAY_LENGTH: (u8, u8) = (13, 1);
    pub const ARRAY_VALUES: (u8, u8) = (13, 2);
    pub const EVENT_SET: (u8, u8) = (15, 1);
    pub const EVENT_CLEAR: (u8, u8) = (15, 2);
    pub const FRAME_VALUES: (u8, u8) = (16, 1);
    pub const THIS_OBJECT: (u8, u8) = (16, 3);
    pub const COMPOSITE: (u8, u8) = (64, 100);
}

/// Event kinds.
pub mod event {
    pub const SINGLE_STEP: u8 = 1;
    pub const BREAKPOINT: u8 = 2;
    pub const EXCEPTION: u8 = 4;
    pub const THREAD_START: u8 = 6;
    pub const THREAD_DEATH: u8 = 7;
    pub const CLASS_PREPARE: u8 = 8;
    pub const CLASS_UNLOAD: u8 = 9;
    pub const VM_START: u8 = 90;
    pub const VM_DEATH: u8 = 99;
    pub const VM_DISCONNECTED: u8 = 100;
}

/// Suspend policies.
pub const SUSPEND_THREAD: u8 = 1;
pub const SUSPEND_ALL: u8 = 2;

/// The error when a class was compiled without what was asked (lines, variables).
pub const ABSENT_INFORMATION: u16 = 101;

/// How wide each kind of id is; eight bytes on every JVM in use, asked all the same.
#[derive(Clone, Copy, Debug)]
pub struct Sizes {
    pub field: usize,
    pub method: usize,
    pub object: usize,
    pub reference: usize,
    pub frame: usize,
}

impl Default for Sizes {
    fn default() -> Self {
        Self {
            field: 8,
            method: 8,
            object: 8,
            reference: 8,
            frame: 8,
        }
    }
}

/// A place in the code: a class, a method and an index into its bytecode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Location {
    pub tag: u8,
    pub class: u64,
    pub method: u64,
    pub index: u64,
}

#[derive(Debug)]
pub enum Packet {
    Command { set: u8, command: u8, data: Vec<u8> },
    Reply { id: u32, error: u16, data: Vec<u8> },
}

/// Reads one packet; `None` once the socket is closed.
pub fn read_packet(r: &mut impl Read) -> Option<Packet> {
    let mut head = [0u8; 11];
    r.read_exact(&mut head).ok()?;
    let length = u32::from_be_bytes(head[0..4].try_into().ok()?) as usize;
    let id = u32::from_be_bytes(head[4..8].try_into().ok()?);
    let mut data = vec![0u8; length.checked_sub(11)?];
    r.read_exact(&mut data).ok()?;
    Some(if head[8] & 0x80 != 0 {
        Packet::Reply {
            id,
            error: u16::from_be_bytes([head[9], head[10]]),
            data,
        }
    } else {
        Packet::Command {
            set: head[9],
            command: head[10],
            data,
        }
    })
}

/// Writes one command.
pub fn write_command(w: &mut TcpStream, id: u32, (set, command): (u8, u8), data: &[u8]) -> std::io::Result<()> {
    let mut p = Vec::with_capacity(11 + data.len());
    p.extend(((11 + data.len()) as u32).to_be_bytes());
    p.extend(id.to_be_bytes());
    p.extend([0, set, command]);
    p.extend(data);
    w.write_all(&p)
}

/// What goes after a command's header.
#[derive(Default)]
pub struct Out {
    pub bytes: Vec<u8>,
    sizes: Sizes,
}

impl Out {
    pub fn new(sizes: Sizes) -> Self {
        Self {
            bytes: Vec::new(),
            sizes,
        }
    }
    pub fn u8(mut self, v: u8) -> Self {
        self.bytes.push(v);
        self
    }
    pub fn i32(mut self, v: i32) -> Self {
        self.bytes.extend(v.to_be_bytes());
        self
    }
    pub fn u64(mut self, v: u64) -> Self {
        self.bytes.extend(v.to_be_bytes());
        self
    }
    fn id(mut self, v: u64, size: usize) -> Self {
        self.bytes.extend(&v.to_be_bytes()[8 - size.min(8)..]);
        self
    }
    pub fn object(self, v: u64) -> Self {
        let n = self.sizes.object;
        self.id(v, n)
    }
    pub fn reference(self, v: u64) -> Self {
        let n = self.sizes.reference;
        self.id(v, n)
    }
    pub fn method(self, v: u64) -> Self {
        let n = self.sizes.method;
        self.id(v, n)
    }
    pub fn field(self, v: u64) -> Self {
        let n = self.sizes.field;
        self.id(v, n)
    }
    pub fn frame(self, v: u64) -> Self {
        let n = self.sizes.frame;
        self.id(v, n)
    }
    pub fn str(mut self, s: &str) -> Self {
        self.bytes.extend((s.len() as u32).to_be_bytes());
        self.bytes.extend(s.as_bytes());
        self
    }
    pub fn location(self, l: &Location) -> Self {
        self.u8(l.tag).reference(l.class).method(l.method).u64(l.index)
    }
}

/// Reads what came after a packet's header; short data reads as zeros, never panics.
pub struct In<'a> {
    data: &'a [u8],
    at: usize,
    sizes: Sizes,
}

impl<'a> In<'a> {
    pub fn new(data: &'a [u8], sizes: Sizes) -> Self {
        Self { data, at: 0, sizes }
    }
    fn take(&mut self, n: usize) -> &'a [u8] {
        let start = self.at.min(self.data.len());
        let end = (self.at + n).min(self.data.len());
        self.at += n;
        &self.data[start..end]
    }
    fn number(&mut self, n: usize) -> u64 {
        self.take(n).iter().fold(0u64, |a, b| (a << 8) | u64::from(*b))
    }
    pub fn u8(&mut self) -> u8 {
        self.number(1) as u8
    }
    pub fn u16(&mut self) -> u16 {
        self.number(2) as u16
    }
    pub fn i32(&mut self) -> i32 {
        self.number(4) as u32 as i32
    }
    pub fn u64(&mut self) -> u64 {
        self.number(8)
    }
    pub fn object(&mut self) -> u64 {
        self.number(self.sizes.object)
    }
    pub fn reference(&mut self) -> u64 {
        self.number(self.sizes.reference)
    }
    pub fn method(&mut self) -> u64 {
        self.number(self.sizes.method)
    }
    pub fn field(&mut self) -> u64 {
        self.number(self.sizes.field)
    }
    pub fn frame(&mut self) -> u64 {
        self.number(self.sizes.frame)
    }
    pub fn str(&mut self) -> String {
        let n = self.i32().max(0) as usize;
        String::from_utf8_lossy(self.take(n)).into_owned()
    }
    pub fn location(&mut self) -> Location {
        Location {
            tag: self.u8(),
            class: self.reference(),
            method: self.method(),
            index: self.u64(),
        }
    }
    /// A count, never more than what is left could hold.
    pub fn count(&mut self) -> usize {
        (self.i32().max(0) as usize).min(self.data.len().saturating_sub(self.at))
    }
    /// A value after its tag.
    pub fn value(&mut self, tag: u8) -> Raw {
        let bits = match tag {
            b'B' | b'Z' => self.number(1),
            b'C' | b'S' => self.number(2),
            b'I' | b'F' => self.number(4),
            b'J' | b'D' => self.number(8),
            b'V' => 0,
            _ => self.object(),
        };
        Raw { tag, bits }
    }
    pub fn tagged(&mut self) -> Raw {
        let tag = self.u8();
        self.value(tag)
    }
}

/// A value as the JVM sends it: its tag, and its bits or object id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Raw {
    pub tag: u8,
    pub bits: u64,
}

impl Raw {
    pub fn is_object(&self) -> bool {
        matches!(self.tag, b'L' | b's' | b'[' | b't' | b'g' | b'l' | b'c')
    }
}

/// `Lorg/example/Cart$Line;` → `org.example.Cart$Line`.
pub fn class_name(signature: &str) -> String {
    let s = signature.strip_suffix(';').unwrap_or(signature);
    s.strip_prefix('L').unwrap_or(s).replace('/', ".")
}

/// A field or variable's type, for people: `I` → `int`, `Ljava/lang/String;` → `String`.
pub fn type_name(signature: &str) -> String {
    let mut dims = 0;
    let mut s = signature;
    while let Some(rest) = s.strip_prefix('[') {
        dims += 1;
        s = rest;
    }
    let base = match s {
        "Z" => "boolean".to_string(),
        "B" => "byte".into(),
        "C" => "char".into(),
        "S" => "short".into(),
        "I" => "int".into(),
        "J" => "long".into(),
        "F" => "float".into(),
        "D" => "double".into(),
        "V" => "void".into(),
        other => {
            let full = class_name(other);
            full.rsplit(['.', '$']).next().unwrap_or(&full).to_string()
        }
    };
    format!("{base}{}", "[]".repeat(dims))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_go_out_and_come_back_the_same() {
        let sizes = Sizes::default();
        let o = Out::new(sizes)
            .u8(7)
            .i32(-2)
            .object(0x1234)
            .str("Cart.java")
            .location(&Location {
                tag: 1,
                class: 9,
                method: 10,
                index: 11,
            });
        let mut i = In::new(&o.bytes, sizes);
        assert_eq!(i.u8(), 7);
        assert_eq!(i.i32(), -2);
        assert_eq!(i.object(), 0x1234);
        assert_eq!(i.str(), "Cart.java");
        let l = i.location();
        assert_eq!((l.tag, l.class, l.method, l.index), (1, 9, 10, 11));
        // Past the end reads as nothing.
        assert_eq!(i.i32(), 0);
        assert_eq!(i.str(), "");
    }

    #[test]
    fn a_reply_is_read_from_the_wire() {
        let mut wire = Vec::new();
        wire.extend(15u32.to_be_bytes());
        wire.extend(3u32.to_be_bytes());
        wire.extend([0x80, 0, 101]);
        wire.extend([1, 2, 3, 4]);
        match read_packet(&mut wire.as_slice()) {
            Some(Packet::Reply { id, error, data }) => {
                assert_eq!((id, error, data), (3, ABSENT_INFORMATION, vec![1, 2, 3, 4]));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn signatures_read_as_people_write_types() {
        assert_eq!(class_name("Lorg/example/Cart$Line;"), "org.example.Cart$Line");
        assert_eq!(
            class_name("Ljava/lang/invoke/LambdaForm$MH"),
            "java.lang.invoke.LambdaForm$MH"
        );
        assert_eq!(type_name("I"), "int");
        assert_eq!(type_name("[[Ljava/lang/String;"), "String[][]");
        assert_eq!(type_name("Lorg/example/Cart$Line;"), "Line");
    }
}
