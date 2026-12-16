//! The pseudo-terminal with a scanner on its output. The event loop reads
//! the shell's output through [`TapReader`], which looks for notification
//! sequences in the same bytes before the parser takes them. Nothing is
//! copied, held back or changed on the way.

use std::fs::File;
use std::io::{self, Read};
use std::sync::Arc;

use alacritty_terminal::event::{OnResize, WindowSize};
use alacritty_terminal::tty::{ChildEvent, EventedPty, EventedReadWrite, Pty};
use polling::{Event, PollMode, Poller};

use super::alert::Scanner;
use super::events::EventProxy;

/// Reads output and tells the window of each notification sequence in it.
pub struct TapReader<R> {
    inner: R,
    scanner: Scanner,
    proxy: EventProxy,
}

impl<R> TapReader<R> {
    pub fn new(inner: R, proxy: EventProxy) -> Self {
        Self {
            inner,
            scanner: Scanner::default(),
            proxy,
        }
    }
}

impl<R: Read> Read for TapReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read(buf)?;
        let Self { scanner, proxy, .. } = self;
        scanner.feed(&buf[..read], |call| proxy.call(call));
        Ok(read)
    }
}

/// A pty whose output is read through a [`TapReader`]. The reader has a
/// copy of the pty's file handle; polling, writing and the child's exit
/// still go through the pty itself.
pub struct Tapped {
    pty: Pty,
    reader: TapReader<File>,
}

impl Tapped {
    pub fn new(pty: Pty, proxy: EventProxy) -> io::Result<Self> {
        let file = pty.file().try_clone()?;
        Ok(Self {
            pty,
            reader: TapReader::new(file, proxy),
        })
    }
}

impl EventedReadWrite for Tapped {
    type Reader = TapReader<File>;
    type Writer = File;

    unsafe fn register(
        &mut self,
        poll: &Arc<Poller>,
        interest: Event,
        mode: PollMode,
    ) -> io::Result<()> {
        // SAFETY: the pty is owned by this value, which the event loop
        // keeps until it deregisters it, as the trait asks.
        unsafe { self.pty.register(poll, interest, mode) }
    }

    fn reregister(
        &mut self,
        poll: &Arc<Poller>,
        interest: Event,
        mode: PollMode,
    ) -> io::Result<()> {
        self.pty.reregister(poll, interest, mode)
    }

    fn deregister(&mut self, poll: &Arc<Poller>) -> io::Result<()> {
        self.pty.deregister(poll)
    }

    fn reader(&mut self) -> &mut Self::Reader {
        &mut self.reader
    }

    fn writer(&mut self) -> &mut Self::Writer {
        self.pty.writer()
    }
}

impl OnResize for Tapped {
    fn on_resize(&mut self, size: WindowSize) {
        self.pty.on_resize(size);
    }
}

impl EventedPty for Tapped {
    fn next_child_event(&mut self) -> Option<ChildEvent> {
        self.pty.next_child_event()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::term::alert::Call;
    use crate::term::events::queue;

    #[test]
    fn the_reader_passes_every_byte_on_and_reports_calls() {
        let output: &[u8] = b"line\x1b]9;Done\x07more\x1b]777;notify;A;B\x1b\\end";
        let (sender, mut receiver) = queue();
        let proxy = EventProxy::new(4, sender);
        let mut reader = TapReader::new(output, proxy.clone());
        let mut copied = Vec::new();
        let mut buf = [0u8; 5];
        loop {
            let read = reader.read(&mut buf).unwrap();
            if read == 0 {
                break;
            }
            copied.extend_from_slice(&buf[..read]);
            // The UI takes each call as it comes.
            while let Ok(event) = receiver.try_recv() {
                assert_eq!(event.id, 4);
                let Some(Call::Message(text)) = event.call else {
                    panic!("{event:?}");
                };
                copied.extend_from_slice(format!("[{text}]").as_bytes());
                proxy.call_taken();
            }
        }
        let text = String::from_utf8_lossy(&copied);
        assert!(text.starts_with("line\x1b]9;Done"), "{text}");
        assert!(text.contains("[Done]") && text.contains("[A: B]"), "{text}");
        let plain: String = text.replace("[Done]", "").replace("[A: B]", "");
        assert_eq!(plain.as_bytes(), output);
    }
}
