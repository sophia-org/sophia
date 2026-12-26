//! A fixed 60 Hz workload on the second authenticated attachment.
//! Time the two processes with their own clocks. No cross-task clock subtraction.
use super::*;
use crate::storage;
use sophia_linux_peer::{FrameTimer, resident_bytes};

const HZ: usize = 60;
pub(super) const WARM: usize = 30;
const BILLION: u64 = 1_000_000_000;
const WORDS: usize = 24;
pub(super) const REPORT_BYTES: usize = WORDS * 8;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum Path {
    Reference,
    Staged,
    Direct,
}
impl Path {
    fn name(self) -> &'static str {
        match self {
            Self::Reference => "reference",
            Self::Staged => "staged",
            Self::Direct => "direct",
        }
    }
}

#[derive(Copy, Clone, Debug)]
pub(super) struct Plan {
    pub frames: usize,
    pub slow: bool,
    pub profile: bool,
    pub path: Path,
}

impl Plan {
    pub fn parse(mode: &str) -> io::Result<Option<Self>> {
        let Some(arg) = mode.strip_prefix("stream-") else {
            return Ok(None);
        };
        let mut parts = arg.split(':');
        let seconds: usize = parts.next().unwrap_or_default().parse().map_err(error)?;
        let mut slow = false;
        let mut profile = false;
        let mut path = None;
        for part in parts {
            match part {
                "--slow" if !slow => slow = true,
                "--profile" if !profile => profile = true,
                "--reference" if path.is_none() => path = Some(Path::Reference),
                "--staged" if path.is_none() => path = Some(Path::Staged),
                "--direct" if path.is_none() => path = Some(Path::Direct),
                _ => return Err(io::ErrorKind::InvalidInput.into()),
            }
        }
        require(
            storage::CASE == "ring" && (1..=120).contains(&seconds),
            "session-ring only, use 1 to 120 seconds",
        )?;
        Ok(Some(Self {
            frames: seconds * HZ,
            slow,
            profile,
            path: path.unwrap_or(Path::Direct),
        }))
    }

    pub fn stall(self, index: usize) -> bool {
        self.slow && index % 30 == 15
    }
}

pub(super) fn count(plan: Option<Plan>, phase: usize) -> usize {
    match (plan, phase) {
        (Some(p), 1) => WARM + p.frames,
        _ => storage::BATCH,
    }
}

fn tick(n: u64) -> Duration {
    Duration::from_nanos((n * BILLION).div_ceil(HZ as u64))
}

fn microseconds(d: Duration) -> u64 {
    d.as_micros() as u64
}

fn quantiles(values: &mut [u64]) -> [u64; 4] {
    values.sort_unstable();
    [50usize, 95, 99, 100].map(|p| values[(p * values.len()).div_ceil(100) - 1])
}

struct Baseline {
    cpu: i64,
    rss: u64,
    start: Instant,
}
impl Baseline {
    fn new() -> io::Result<Self> {
        let rss = resident_bytes()?.0;
        Ok(Self {
            cpu: controls::cpu(),
            rss,
            start: Instant::now(),
        })
    }
    fn usage(&self) -> io::Result<[u64; 4]> {
        let cpu = controls::cpu()
            .checked_sub(self.cpu)
            .ok_or(io::ErrorKind::InvalidData)?;
        let (end, peak) = resident_bytes()?;
        Ok([cpu.try_into().map_err(error)?, self.rss, end, peak])
    }
}

pub(super) struct Producer {
    timer: FrameTimer,
    base: Baseline,
    slot: u64,
    late: u64,
    render_ack: Vec<u64>,
    publish_ack: Vec<u64>,
    gap: Vec<u64>,
    first_ack: Option<Instant>,
    last_ack: Option<Instant>,
    pub draw_cpu: u64,
    pub publish_cpu: u64,
}

impl Producer {
    pub fn start(plan: Plan) -> io::Result<Self> {
        let render_ack = Vec::with_capacity(plan.frames);
        let publish_ack = Vec::with_capacity(plan.frames);
        let gap = Vec::with_capacity(plan.frames - 1);
        Ok(Self {
            timer: FrameTimer::new()?,
            base: Baseline::new()?,
            slot: 0,
            late: 0,
            render_ack,
            publish_ack,
            gap,
            first_ack: None,
            last_ack: None,
            draw_cpu: 0,
            publish_cpu: 0,
        })
    }

    // Select the latest due slot after a late wake or slow acknowledgement.
    // Do not publish a backlog to catch up. All deadlines use the same origin.
    pub fn pace(&mut self) -> io::Result<Instant> {
        let due = self.base.start + tick(self.slot);
        self.timer.wait_until(due)?;
        let now = Instant::now();
        let elapsed = now.duration_since(self.base.start);
        self.slot = self
            .slot
            .max((elapsed.as_nanos() * HZ as u128 / BILLION as u128) as u64);
        Ok(now)
    }

    pub fn released(&mut self, render: Instant, published: Instant) {
        let ack = Instant::now();
        self.first_ack.get_or_insert(ack);
        if let Some(previous) = self.last_ack.replace(ack) {
            self.gap.push(microseconds(ack.duration_since(previous)));
        }
        self.render_ack
            .push(microseconds(ack.duration_since(render)));
        self.publish_ack
            .push(microseconds(ack.duration_since(published)));
        self.slot += 1;
        self.late += u64::from(ack > self.base.start + tick(self.slot));
    }

    pub fn finish(mut self, plan: Plan) -> io::Result<Vec<u8>> {
        require(
            self.render_ack.len() == plan.frames,
            "missing producer samples",
        )?;
        // Actual first-to-last ACK span avoids assuming the target cadence
        // or charging a fictitious final idle interval.
        let last = self.last_ack.ok_or(io::ErrorKind::InvalidData)?;
        let span = last.duration_since(self.first_ack.ok_or(io::ErrorKind::InvalidData)?);
        let elapsed = last.duration_since(self.base.start);
        let usage = self.base.usage()?;
        let mut report = Vec::with_capacity(REPORT_BYTES);
        for word in [
            2,
            plan.frames as u64,
            microseconds(elapsed),
            self.slot - plan.frames as u64,
            self.late,
        ]
        .into_iter()
        .chain(usage)
        .chain(quantiles(&mut self.render_ack))
        .chain(quantiles(&mut self.publish_ack))
        .chain(quantiles(&mut self.gap))
        .chain([microseconds(span), self.draw_cpu, self.publish_cpu])
        {
            report.extend_from_slice(&word.to_le_bytes());
        }
        require(report.len() == REPORT_BYTES, "producer report size")?;
        Ok(report)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Report([u64; WORDS]);

impl Report {
    pub fn decode(plan: Plan, data: &[u8]) -> Option<Self> {
        if data.len() != REPORT_BYTES {
            return None;
        }
        let mut words = [0; WORDS];
        for (word, bytes) in words.iter_mut().zip(data.chunks_exact(8)) {
            *word = u64::from_le_bytes(bytes.try_into().ok()?);
        }
        (words[0] == 2
            && words[1] == plan.frames as u64
            && words[2] > 0
            && words[4] <= words[1]
            && words[9..13].is_sorted()
            && words[13..17].is_sorted()
            && words[17..21].is_sorted()
            && words[21] > 0
            && words[21] <= words[2]
            && words[22]
                .checked_add(words[23])
                .is_some_and(|n| n <= words[5])
            && (plan.profile || words[22..] == [0, 0]))
        .then_some(Self(words))
    }
}

pub(super) struct Consumer {
    pub plan: Plan,
    begin: Option<Baseline>,
    usage: Option<[u64; 4]>,
    captures: Vec<u64>,
    stalls: usize,
    pub stages: [u64; 4],
    pub report: Option<Report>,
}

impl Consumer {
    pub fn new(plan: Plan) -> Self {
        Self {
            plan,
            begin: None,
            usage: None,
            captures: Vec::with_capacity(plan.frames),
            stalls: 0,
            stages: [0; 4],
            report: None,
        }
    }
    pub fn warm(&mut self) -> io::Result<()> {
        self.begin = Some(Baseline::new()?);
        Ok(())
    }

    pub fn before(&mut self) -> Instant {
        if self.plan.stall(self.captures.len()) {
            // Diagnostic only. Hold the one authenticated read and withhold
            // release. This wait belongs in render-to-ack, not capture time.
            std::thread::sleep(Duration::from_millis(50));
            self.stalls += 1;
        }
        Instant::now()
    }

    pub fn after(&mut self, start: Instant) {
        self.captures.push(microseconds(start.elapsed()));
    }

    pub fn stop(&mut self) -> io::Result<()> {
        self.usage = Some(
            self.begin
                .take()
                .ok_or(io::ErrorKind::InvalidData)?
                .usage()?,
        );
        Ok(())
    }

    pub fn finish(mut self) -> io::Result<()> {
        let report = self.report.ok_or(io::ErrorKind::InvalidData)?.0;
        let [consumer, c0, c1, peak_c] = self.usage.ok_or(io::ErrorKind::InvalidData)?;
        require(
            self.captures.len() == self.plan.frames,
            "missing consumer samples",
        )?;
        let frames = self.plan.frames;
        let skipped = report[3];
        require(
            !self.plan.slow
                || (self.stalls == frames / 30
                    && skipped >= self.stalls as u64
                    && report[16] >= 50_000),
            "no observed backpressure",
        )?;
        let captures = quantiles(&mut self.captures);
        let producer = report[5];
        let span = report[21];
        let fps = (frames - 1) as f64 * 1e6 / span as f64;
        let details = if self.plan.profile {
            let [before, copy, probe, after] = self.stages;
            let other = consumer
                .checked_sub(self.stages.iter().sum())
                .ok_or(io::ErrorKind::InvalidData)?;
            format!(
                r#""profile_cpu_us":{{"draw":{},"publish":{},"producer_other":{},"auth_before":{before},"private_copy":{copy},"probe":{probe},"auth_after":{after},"session_other":{other}}},"#,
                report[22],
                report[23],
                producer - report[22] - report[23]
            )
        } else {
            String::new()
        };
        crate::report(format_args!(
            concat!(
                r#"{{"case":"stream","path":"{}",{}"target_hz":{},"frames":{},"warmup":{},"elapsed_us":{},"ack_span_us":{},"fps":{:.3},"#,
                r#""skipped":{},"late":{},"stalls":{},"producer_cpu_us":{},"consumer_cpu_us":{},"#,
                r#""producer_us_per_frame":{:.3},"consumer_us_per_frame":{:.3},"#,
                r#""producer_rss_bytes":{:?},"consumer_rss_bytes":{:?},"#,
                r#""render_ack_us":{:?},"publish_ack_us":{:?},"capture_us":{:?},"ack_gap_us":{:?},"#,
                r#""bytes_per_frame":{},"inflight_limit":1,"reset_denied":true,"stale_denied":true,"revoked":true,"reaped":true}}"#
            ),
            self.plan.path.name(),
            details,
            HZ,
            frames,
            WARM,
            report[2],
            span,
            fps,
            skipped,
            report[4],
            self.stalls,
            producer,
            consumer,
            producer as f64 / frames as f64,
            consumer as f64 / frames as f64,
            &report[6..9],
            [c0, c1, peak_c],
            &report[9..13],
            &report[13..17],
            captures,
            &report[17..21],
            sophia_linux_peer::FRAME_BYTES,
        ))
    }
}
