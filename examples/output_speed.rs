//! Measures what the notification scanner costs a terminal's reader:
//!
//!   cargo run --release --example output_speed
//!
//! It parses made-up output as the reader thread does, in 64 KiB reads,
//! once with the parser alone and once with the scanner in front, and
//! prints both rates. The two are run in turns, ten times each, each
//! going first half the time, and each figure is the best of its ten.

use std::io::Write;
use std::time::Instant;

use alacritty_terminal::term::test::TermSize;
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
use krang_desktop::term::alert::Scanner;
use krang_desktop::term::events::{EventProxy, queue};

/// Seconds to parse `bytes` once, with or without the scanner.
fn parse(bytes: &[u8], scan: bool) -> f64 {
    std::iter::once(())
        .map(|()| {
            let (sender, _receiver) = queue();
            let proxy = EventProxy::new(1, sender);
            let mut term = Term::new(Config::default(), &TermSize::new(120, 40), proxy.clone());
            let mut parser: Processor<StdSyncHandler> = Processor::new();
            let mut scanner = Scanner::default();
            let start = Instant::now();
            for chunk in bytes.chunks(64 * 1024) {
                if scan {
                    scanner.feed(chunk, |call| proxy.call(call));
                }
                parser.advance(&mut term, chunk);
            }
            start.elapsed().as_secs_f64()
        })
        .sum()
}

fn main() {
    let mut plain = Vec::new();
    let mut colour = Vec::new();
    for line in 0..3_000_000 {
        writeln!(plain, "{line}").unwrap();
        if line < 600_000 {
            write!(
                colour,
                "\x1b[32mok\x1b[0m {line} \x1b]8;;https://example.com\x1b\\"
            )
            .unwrap();
            writeln!(colour, "link\x1b]8;;\x1b\\ \x1b[1;31m{line}\x1b[0m").unwrap();
        }
    }
    for (name, bytes) in [("seq", plain), ("colour", colour)] {
        let megabytes = bytes.len() as f64 / 1e6;
        // Taken in turns, so a busy moment on the machine falls on both.
        let (mut before, mut after) = (f64::MAX, f64::MAX);
        for turn in 0..10 {
            if turn % 2 == 0 {
                before = before.min(parse(&bytes, false));
                after = after.min(parse(&bytes, true));
            } else {
                after = after.min(parse(&bytes, true));
                before = before.min(parse(&bytes, false));
            }
        }
        let start = Instant::now();
        Scanner::default().feed(&bytes, |_| {});
        let alone = start.elapsed().as_secs_f64();
        println!(
            "{name}: {megabytes:.0} MB, parser alone {:.0} MB/s, scanner and parser {:.0} MB/s ({:+.1}% time), scanner alone {:.0} MB/s",
            megabytes / before,
            megabytes / after,
            (after / before - 1.0) * 100.0,
            megabytes / alone,
        );
    }
}
