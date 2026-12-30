//! One run of fisherman: the recipe goes in, its lines come out.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// What fisherman says for a run that installs nothing.
const TRANSCRIPT: &str = include_str!("../../progress/dry-run-transcript.ndjson");

/// What fisherman said since the last one.
pub struct Batch {
    pub lines: Vec<String>,
    /// Since the start.
    pub elapsed: Duration,
    /// It is over, with this exit code; none inside when a signal ended it. The last batch.
    pub over: Option<Option<i32>>,
}

enum Said {
    Line(String),
    /// It is over, with this exit code; none when a signal ended it.
    Over(Option<i32>),
}

/// Starts `argv` as the leader of a process group of its own, which is what a cancel ends, and
/// gives it `recipe` on its standard input. `batch` gets what it says, on a thread of its own.
/// Returns its process id.
pub fn start(
    argv: &[String],
    recipe: Vec<u8>,
    batch: impl FnMut(Batch) + Send + 'static,
) -> std::io::Result<u32> {
    let mut child = Command::new(&argv[0])
        .args(&argv[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()?;
    let id = child.id();
    let (said, heard) = mpsc::channel();
    if let Some(stdout) = child.stdout.take() {
        read(stdout, said.clone());
    }
    if let Some(stderr) = child.stderr.take() {
        read(stderr, said.clone());
    }
    let stdin = child.stdin.take();
    std::thread::spawn(move || {
        if let Some(mut stdin) = stdin {
            // One that is gone already says why with its exit code. Fisherman reads to the
            // end, so the input is closed right after.
            let _ = stdin.write_all(&recipe);
        }
        let code = child.wait().ok().and_then(|status| status.code());
        // What it said last can still be on its way.
        std::thread::sleep(Duration::from_millis(300));
        let _ = said.send(Said::Over(code));
    });
    std::thread::spawn(move || tell(heard, batch));
    Ok(id)
}

/// Plays the transcript of a dry run instead.
pub fn start_demo(batch: impl FnMut(Batch) + Send + 'static) {
    let (said, heard) = mpsc::channel();
    std::thread::spawn(move || {
        for line in TRANSCRIPT.lines().filter(|l| !l.trim().is_empty()) {
            std::thread::sleep(Duration::from_millis(400));
            if said.send(Said::Line(line.into())).is_err() {
                return;
            }
        }
        std::thread::sleep(Duration::from_secs(1));
        let _ = said.send(Said::Over(Some(0)));
    });
    std::thread::spawn(move || tell(heard, batch));
}

/// The transcript up to where most of the image is there, for a picture of the page.
pub fn half_way() -> impl Iterator<Item = &'static str> {
    let mut over = false;
    TRANSCRIPT.lines().take_while(move |line| {
        let before = !over;
        over |= line.contains("47/71");
        before
    })
}

fn read(pipe: impl Read + Send + 'static, said: Sender<Said>) {
    std::thread::spawn(move || {
        let mut pipe = BufReader::new(pipe);
        let mut line = Vec::new();
        // A line that is not UTF-8 must not end the reading: a full pipe stops the install.
        while pipe.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
            let text = String::from_utf8_lossy(&line).trim_end().to_owned();
            line.clear();
            // The pipe is read to its end also when nobody listens.
            let _ = said.send(Said::Line(text));
        }
    });
}

/// Hands on what is said, a tenth of a second's worth at once, and at least once a second.
fn tell(heard: mpsc::Receiver<Said>, mut said: impl FnMut(Batch)) {
    let started = Instant::now();
    let mut lines = Vec::new();
    let mut shown = 0;
    loop {
        let over = match heard.recv_timeout(Duration::from_millis(100)) {
            Ok(Said::Line(line)) => {
                lines.push(line);
                std::thread::sleep(Duration::from_millis(100));
                None
            }
            Ok(Said::Over(code)) => Some(code),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let mut over = over;
        while let Ok(said) = heard.try_recv() {
            match said {
                Said::Line(line) => lines.push(line),
                Said::Over(code) => over = Some(code),
            }
        }
        let elapsed = started.elapsed();
        if lines.is_empty() && over.is_none() && elapsed.as_secs() == shown {
            continue;
        }
        shown = elapsed.as_secs();
        said(Batch {
            lines: std::mem::take(&mut lines),
            elapsed,
            over,
        });
        if over.is_some() {
            return;
        }
    }
}
