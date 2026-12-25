//! A password box must not leave what was typed into it in memory. This
//! types a password, then searches the whole process for it. Alone in its
//! file, so that no other test runs in the process.
#![cfg(target_os = "linux")]

use std::fs::File;
use std::os::unix::fs::FileExt;

use limitless_ui::prelude::*;

const LEN: usize = 48;
/// The allocator writes over the start of a freed block, which would hide a
/// copy: search for what comes after that.
const SKIP: usize = 16;
/// The password is only ever whole inside the box: here it is scrambled.
const SCRAMBLE: u8 = 0x5a;

fn scrambled() -> [u8; LEN] {
    std::array::from_fn(|i| (b'A' + (i * 7 % 26) as u8) ^ SCRAMBLE)
}

/// How often the password (past `SKIP`) is in memory.
fn copies() -> usize {
    let needle = &scrambled()[SKIP..];
    let memory = File::open("/proc/self/mem").unwrap();
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap();
    let mut buffer = vec![0u8; 1 << 16];
    let own = buffer.as_ptr() as u64..buffer.as_ptr() as u64 + buffer.len() as u64;
    let mut found = 0;
    for line in maps.lines().filter(|l| l.contains(" rw") && !l.contains("[v")) {
        let (from, to) = line.split(' ').next().unwrap().split_once('-').unwrap();
        let (mut at, end) = (u64::from_str_radix(from, 16).unwrap(), u64::from_str_radix(to, 16).unwrap());
        while at < end {
            // Not the buffer itself, which holds what was read before.
            if own.contains(&at) {
                at = own.end;
                continue;
            }
            let stop = if at < own.start { end.min(own.start) } else { end };
            let want = buffer.len().min((stop - at) as usize);
            let Ok(n @ 1..) = memory.read_at(&mut buffer[..want], at) else { break };
            found += buffer[..n]
                .windows(needle.len())
                .filter(|w| w.iter().zip(needle).all(|(a, b)| a ^ SCRAMBLE == *b))
                .count();
            // Overlap, for a copy across two reads.
            at += if n == want && at + (n as u64) < stop { (n - needle.len() + 1) as u64 } else { n as u64 };
        }
    }
    found
}

fn type_password(field: &TextBox) {
    for c in scrambled() {
        field.key(&Key::Text(char::from(c ^ SCRAMBLE).to_string()));
    }
}

fn draw(field: &TextBox, text: &Text) {
    field.layout(text, Point::ZERO, Constraints::loose(Size::new(300.0, 100.0)));
    Frame::new().render(300, 100, 1.0, text, |c| field.paint(c, &Input::default()));
}

#[test]
fn nothing_is_left_of_a_password() {
    let text = Text::from_bytes(include_bytes!("fonts/DejaVuSans.ttf").to_vec()).unwrap();
    assert_eq!(copies(), 0);

    // The search works: an ordinary box keeps the text it had, for undo.
    let plain = TextBox::new();
    type_password(&plain);
    plain.clear();
    let left = copies();
    assert!(left > 0, "the search finds nothing");

    let field = TextBox::new().password(true).validator(|s| if s.len() > 3 { Ok(()) } else { Err("short".into()) });
    type_password(&field);
    draw(&field, &text);
    assert_eq!(copies(), left + 1, "only the text itself");
    field.set_revealed(true);
    draw(&field, &text);
    field.key(&Key::Backspace);
    field.key(&Key::Undo);
    field.set_text("");
    assert_eq!(copies(), left, "after emptying it");

    type_password(&field);
    field.clear();
    assert_eq!(copies(), left, "after clearing it");

    type_password(&field);
    drop(field);
    assert_eq!(copies(), left, "after dropping it");
}
