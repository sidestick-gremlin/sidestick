//! What goes over a Loupedeck's serial port: a WebSocket-like handshake, then small frames both ways (IDEAS.md "The
//! Loupedeck as an input device", "Seen on a real device"). Pure: bytes in, messages out.

/// Asks for a session. LF line ends: the device wants them so.
pub const HANDSHAKE: &[u8] = b"GET /index.html\nHTTP/1.1\nConnection: Upgrade\nUpgrade: websocket\nSec-WebSocket-Key: 123abc\n\n";
/// Ends the session: the device clears its screen and puts its buttons back to its own blue. A session that ended
/// without it (a crash) leaves the device deaf to the next handshake until this is sent.
pub const CLOSE: &[u8] = &[0x88, 0x80, 0, 0, 0, 0];

const FRAME: u8 = 0x82;
const CLOSED: u8 = 0x88;
const BUTTON_COLOR: u8 = 0x02;
const BRIGHTNESS: u8 = 0x09;
const DRAW: u8 = 0x0F;
const FRAMEBUFFER: u8 = 0x10;
const VIBRATE: u8 = 0x1B;
/// The motor's pattern for a press (picked among all of them by hand). Never 118: it hums for 10 s and can't be stopped.
const BUZZ: u8 = 123;
/// The Live's one screen.
const SCREEN: [u8; 2] = [0x00, 0x4D];

/// The screen's full brightness, as the device is after a plug.
pub const FULL: u8 = 10;

/// The first round button's id, in its messages and its color's command.
pub const ROUND_ID: u8 = 7;

/// What the device says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Message {
    /// A round button, or a knob's press.
    Button { id: u8, down: bool },
    /// One click of a knob.
    Turn { id: u8, right: bool },
    /// A finger down on the screen or moved. `mark`: a number the device gives with it, mostly the same while it stays but
    /// not always (38, 46, 47, 50… under one finger), and two fingers may have the same. Never a finger's name.
    Touch { mark: u8, x: u16, y: u16 },
    /// Lifted: where it last was, exactly.
    Lift { x: u16, y: u16 },
}

/// The bytes read, cut into messages whatever the size of the reads.
#[derive(Debug, Default)]
pub struct Reader {
    bytes: Vec<u8>,
    /// The handshake's answer came: frames from there on.
    open: bool,
}

impl Reader {
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The bytes just read, and every whole message they complete.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Message> {
        self.bytes.extend_from_slice(bytes);
        if !self.open {
            let Some(end) = find(&self.bytes, b"\r\n\r\n") else {
                // What an old session left in the pipe: the answer is under 300 bytes.
                if self.bytes.len() > 8192 {
                    self.bytes.drain(..4096);
                }
                return Vec::new();
            };
            let accepted = find(&self.bytes[..end], b"HTTP/1.1 101").is_some();
            self.bytes.drain(..end + 4);
            if !accepted {
                return Vec::new();
            }
            self.open = true;
        }
        let mut out = Vec::new();
        let mut at = 0;
        while let Some(rest) = self.bytes.get(at..).filter(|r| r.len() >= 2) {
            // Out of step (never seen): the next byte that starts a frame.
            if !matches!(rest[0], FRAME | CLOSED) {
                at += 1;
                continue;
            }
            let end = 2 + usize::from(rest[1]);
            let Some(body) = rest.get(2..end) else {
                break;
            };
            if rest[0] == FRAME {
                out.extend(message(body));
            }
            at += end;
        }
        self.bytes.drain(..at);
        out
    }
}

fn find(all: &[u8], what: &[u8]) -> Option<usize> {
    all.windows(what.len()).position(|w| w == what)
}

/// `[length, command, transaction, body…]`. None: an answer to one of ours, or a message we have no use for.
fn message(m: &[u8]) -> Option<Message> {
    let word = |a: u8, b: u8| u16::from_be_bytes([a, b]);
    match *m.get(1..)? {
        [0x00, _, id, state, ..] => Some(Message::Button {
            id,
            down: state == 0,
        }),
        [0x01, _, id, delta, ..] if delta != 0 => Some(Message::Turn {
            id,
            right: delta < 0x80,
        }),
        [0x4D, _, _, x1, x0, y1, y0, mark, ..] => Some(Message::Touch {
            mark,
            x: word(x1, x0),
            y: word(y1, y0),
        }),
        [0x6D, _, _, x1, x0, y1, y0, ..] => Some(Message::Lift {
            x: word(x1, x0),
            y: word(y1, y0),
        }),
        _ => None,
    }
}

/// A command, framed. `transaction`: 1 to 255, given back in the device's answer.
fn command(cmd: u8, transaction: u8, body: &[u8]) -> Vec<u8> {
    let len = 3 + body.len();
    let mut out = Vec::with_capacity(14 + len);
    if len < 0x80 {
        out.extend([FRAME, 0x80 + len as u8, 0, 0, 0, 0]);
    } else {
        out.extend([FRAME, 0xFF, 0, 0, 0, 0]);
        out.extend((len as u32).to_be_bytes());
        out.extend([0; 4]);
    }
    out.extend([len.min(255) as u8, cmd, transaction]);
    out.extend(body);
    out
}

/// A picture for a rectangle of the screen, its corner at (`x`, `y`), RGB565, a row after the other; shown by [`show`].
pub fn picture(transaction: u8, x: u16, y: u16, width: u16, pixels: &[u16]) -> Vec<u8> {
    let height = (pixels.len() / usize::from(width)) as u16;
    let mut body = Vec::with_capacity(10 + pixels.len() * 2);
    body.extend(SCREEN);
    for n in [x, y, width, height] {
        body.extend(n.to_be_bytes());
    }
    for p in pixels {
        body.extend(p.to_le_bytes());
    }
    command(FRAMEBUFFER, transaction, &body)
}

/// A round button's color, `button` from the left (0 to 7).
pub fn button_color(transaction: u8, button: u8, r: u8, g: u8, b: u8) -> Vec<u8> {
    command(BUTTON_COLOR, transaction, &[ROUND_ID + button, r, g, b])
}

/// The screen's brightness, 0 (black) to [`FULL`]: the keys and the strips, not the round buttons.
pub fn brightness(transaction: u8, level: u8) -> Vec<u8> {
    command(BRIGHTNESS, transaction, &[level.min(FULL)])
}

/// A short hum under the finger.
pub fn buzz(transaction: u8) -> Vec<u8> {
    command(VIBRATE, transaction, &[BUZZ])
}

/// Shows the pictures sent since the last one.
pub fn show(transaction: u8) -> Vec<u8> {
    command(DRAW, transaction, &SCREEN)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &[u8] = b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\r\n";

    fn open() -> Reader {
        let mut r = Reader::default();
        assert!(r.feed(ANSWER).is_empty());
        assert!(r.is_open());
        r
    }

    /// The probe's own bytes.
    #[test]
    fn the_devices_messages_read() {
        let mut r = open();
        let mut bytes = vec![0x82, 0x04, 0x04, 0x73, 0x00, 0x0A]; // the handshake's echo: ignored
        bytes.extend([0x82, 5, 0x05, 0, 0, 0x07, 0]);
        bytes.extend([0x82, 5, 0x05, 0, 0, 0x07, 1]);
        bytes.extend([0x82, 5, 0x05, 1, 0, 0x01, 0xFF]);
        bytes.extend([0x82, 5, 0x05, 1, 0, 0x01, 0x01]);
        bytes.extend([0x82, 9, 0x09, 0x4D, 0, 0, 0x01, 0x13, 0, 0x1D, 0x0C]);
        bytes.extend([0x82, 9, 0x09, 0x6D, 0, 0, 0x01, 0x13, 0, 0x1D, 0x0C]);
        bytes.extend([0x82, 4, 0x04, 0x09, 0x01, 0x01]); // an answer to one of ours
        let want = [
            Message::Button { id: 7, down: true },
            Message::Button { id: 7, down: false },
            Message::Turn {
                id: 1,
                right: false,
            },
            Message::Turn { id: 1, right: true },
            Message::Touch {
                mark: 12,
                x: 0x113,
                y: 0x1D,
            },
            Message::Lift { x: 0x113, y: 0x1D },
        ];
        assert_eq!(r.feed(&bytes), want);
        // The same, a byte at a time.
        let mut r = open();
        let one_by_one: Vec<Message> = bytes.iter().flat_map(|&b| r.feed(&[b])).collect();
        assert_eq!(one_by_one, want);
    }

    #[test]
    fn nothing_is_read_before_the_answer() {
        let mut r = Reader::default();
        // An old session's touches still in the pipe, then the answer and a button at once.
        let mut bytes = vec![0x82, 5, 0x05, 0, 0, 0x07, 0];
        bytes.extend(ANSWER);
        bytes.extend([0x82, 5, 0x05, 0, 0, 0x08, 0]);
        assert_eq!(r.feed(&bytes), [Message::Button { id: 8, down: true }]);
    }

    #[test]
    fn a_short_or_odd_frame_is_harmless() {
        let mut r = open();
        assert!(
            r.feed(&[0x82, 0, 0x82, 1, 0x05, 0x82, 3, 3, 0, 0])
                .is_empty()
        );
        assert!(r.feed(&[0x55, 0x55, 0x88, 2, 3, 0xE8]).is_empty());
        assert_eq!(
            r.feed(&[0x82, 5, 5, 0, 0, 9, 0]),
            [Message::Button { id: 9, down: true }]
        );
    }

    #[test]
    fn commands_are_framed_as_the_probes() {
        assert_eq!(show(3), [0x82, 0x85, 0, 0, 0, 0, 0x05, 0x0F, 3, 0x00, 0x4D]);
        assert_eq!(
            button_color(4, 1, 255, 128, 0),
            [0x82, 0x87, 0, 0, 0, 0, 0x07, 0x02, 4, 8, 255, 128, 0]
        );
        assert_eq!(brightness(5, 7), [0x82, 0x84, 0, 0, 0, 0, 0x04, 0x09, 5, 7]);
        let p = picture(2, 60, 180, 90, &vec![0x1234; 8100]);
        assert_eq!(p.len(), 14 + 3 + 10 + 16200);
        assert_eq!(
            p[..14],
            [0x82, 0xFF, 0, 0, 0, 0, 0, 0, 0x3F, 0x55, 0, 0, 0, 0]
        );
        assert_eq!(p[14..17], [0xFF, 0x10, 2]);
        assert_eq!(p[17..27], [0, 0x4D, 0, 60, 0, 180, 0, 90, 0, 90]);
        assert_eq!(p[27..29], [0x34, 0x12]);
        let bar = picture(1, 10, 200, 40, &[0; 40 * 3]);
        assert_eq!(
            bar[bar.len() - 250..][..10],
            [0, 0x4D, 0, 10, 0, 200, 0, 40, 0, 3]
        );
    }
}
