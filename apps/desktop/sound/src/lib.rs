//! The microphone and the speaker for `ows_ui::voice`, by the system's own library on each system. A call has its own,
//! with what a conversation needs: this is for one person who speaks a message or hears one.

mod access;
mod rate;

use cpal::{
    Device, Error, ErrorKind, FromSample, SampleFormat, SizedSample, Stream,
    SupportedStreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use futures_channel::oneshot;
use ows_ui::voice::{Heard, Held, Mute, Opened, Playing, RATE, Samples, Sound};
use rate::{Flow, Rate};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc,
    },
    time::Duration,
};

/// This computer's devices. Nothing is opened and nobody is asked before something is recorded or played.
pub fn devices() -> Arc<dyn Sound> {
    Arc::new(Devices)
}

struct Devices;
impl Sound for Devices {
    fn listen(&self, told: Box<dyn Fn(Heard) + Send + Sync>) -> Opened<Held> {
        held(
            "voice-microphone",
            move || {
                access::microphone()?;
                let stream = listen(told.into())?;
                Ok((stream, ()))
            },
            |holds, ()| Box::new(holds) as Held,
        )
    }

    fn play(&self, sound: Arc<Samples>, from: Duration) -> Opened<Box<dyn Playing>> {
        let long = sound.length();
        held(
            "voice-speaker",
            move || play(sound, from),
            move |holds, far| {
                let plays = Plays {
                    far,
                    long,
                    _holds: holds,
                };
                Box::new(plays) as Box<dyn Playing>
            },
        )
    }

    fn read(&self, kind: &str, bytes: &[u8]) -> Option<Samples> {
        matches!(kind, "audio/mpeg" | "audio/mp3").then(|| mp3(bytes))?
    }
}

/// Ends the thread that holds a device, and with it the device, when it is dropped.
struct Holds(#[allow(dead_code)] mpsc::Sender<()>);

/// Opens a device on a thread of its own, and closes it there: a system takes its time for both.
fn held<T: Send + 'static, H: Send + 'static>(
    name: &str,
    open: impl FnOnce() -> Result<(Stream, H), Mute> + Send + 'static,
    made: impl FnOnce(Holds, H) -> T + Send + 'static,
) -> Opened<T> {
    let (answer, answered) = oneshot::channel();
    let thread = std::thread::Builder::new().name(name.into());
    // Where there is no thread the answer never comes, which is a trouble too.
    let _ = thread.spawn(move || {
        let (holds, ended) = mpsc::channel::<()>();
        match open() {
            Ok((stream, state)) => {
                // Whoever wanted it may be gone by now. Then it is closed at once.
                let _ = answer.send(Ok(made(Holds(holds), state)));
                let _ = ended.recv();
                drop(stream);
            }
            Err(mute) => {
                let _ = answer.send(Err(mute));
            }
        }
    });
    answered
}

fn mute(error: Error) -> Mute {
    match error.kind() {
        ErrorKind::PermissionDenied => Mute::Denied,
        ErrorKind::DeviceNotAvailable | ErrorKind::HostUnavailable => Mute::Missing,
        _ => {
            eprintln!("sound: {error}");
            Mute::Other(error.to_string())
        }
    }
}
/// Whether nothing more comes after an error. The system goes on by itself after the others.
fn ends(error: &Error) -> bool {
    use ErrorKind::{DeviceChanged, RealtimeDenied, Xrun};
    !matches!(error.kind(), DeviceChanged | RealtimeDenied | Xrun)
}

/// Does `$open` with the type a device has its values in.
macro_rules! by_format {
    ($format:expr, $open:ident($($given:expr),*)) => {
        match $format {
            SampleFormat::F32 => $open::<f32>($($given),*),
            SampleFormat::F64 => $open::<f64>($($given),*),
            SampleFormat::I8 => $open::<i8>($($given),*),
            SampleFormat::I16 => $open::<i16>($($given),*),
            SampleFormat::I32 => $open::<i32>($($given),*),
            SampleFormat::U8 => $open::<u8>($($given),*),
            SampleFormat::U16 => $open::<u16>($($given),*),
            SampleFormat::U32 => $open::<u32>($($given),*),
            format => Err(Mute::Other(format!("no sound in the format {format}"))),
        }
    };
}

fn listen(told: Arc<dyn Fn(Heard) + Send + Sync>) -> Result<Stream, Mute> {
    let device = cpal::default_host().default_input_device();
    let device = device.ok_or(Mute::Missing)?;
    let config = device.default_input_config().map_err(mute)?;
    let stream = by_format!(config.sample_format(), hear(&device, &config, told))?;
    stream.play().map_err(mute)?;
    Ok(stream)
}

fn hear<T: SizedSample>(
    device: &Device,
    config: &SupportedStreamConfig,
    told: Arc<dyn Fn(Heard) + Send + Sync>,
) -> Result<Stream, Mute>
where
    f32: FromSample<T>,
{
    let mut flow = Flow::new(config.sample_rate(), RATE);
    let channels = usize::from(config.channels().max(1));
    let gone = told.clone();
    device
        .build_input_stream(
            config.config(),
            move |values: &[T], _: &_| {
                let made = flow.take(values.chunks_exact(channels).map(one));
                if !made.is_empty() {
                    told(Heard::Values(made));
                }
            },
            move |error| {
                if ends(&error) {
                    eprintln!("the microphone ended: {error}");
                    gone(Heard::Gone);
                }
            },
            None,
        )
        .map_err(mute)
}
/// One value for all channels. A device with many has a microphone on the first two at most.
fn one<T: SizedSample>(channels: &[T]) -> f32
where
    f32: FromSample<T>,
{
    let used = &channels[..channels.len().min(2)];
    let sum: f32 = used.iter().map(|value| f32::from_sample_(*value)).sum();
    sum / used.len() as f32
}

/// How far a recording is that plays.
#[derive(Default)]
struct Far {
    /// In microseconds of the recording, by what was given to the speaker.
    at: AtomicU64,
    over: AtomicBool,
}
struct Plays {
    far: Arc<Far>,
    long: Duration,
    _holds: Holds,
}
impl Playing for Plays {
    fn at(&self) -> Option<Duration> {
        let at = Duration::from_micros(self.far.at.load(Relaxed));
        (!self.far.over.load(Relaxed)).then(|| at.min(self.long))
    }
}

fn play(sound: Arc<Samples>, from: Duration) -> Result<(Stream, Arc<Far>), Mute> {
    let device = cpal::default_host().default_output_device();
    let device = device.ok_or(Mute::Missing)?;
    let config = device.default_output_config().map_err(mute)?;
    let far = Arc::<Far>::default();
    far.at.store(from.as_micros() as u64, Relaxed);
    let stream = by_format!(
        config.sample_format(),
        speak(&device, &config, sound, from, far.clone())
    )?;
    stream.play().map_err(mute)?;
    Ok((stream, far))
}

fn speak<T: SizedSample + FromSample<f32>>(
    device: &Device,
    config: &SupportedStreamConfig,
    sound: Arc<Samples>,
    from: Duration,
    far: Arc<Far>,
) -> Result<Stream, Mute> {
    let speaker = config.sample_rate();
    let mut voice = Voice::new(sound, speaker, from);
    let channels = usize::from(config.channels().max(1));
    let ended = far.clone();
    device
        .build_output_stream(
            config.config(),
            move |values: &mut [T], info: &cpal::OutputCallbackInfo| {
                let time = info.timestamp();
                let late = time.playback.checked_duration_since(time.callback);
                let begins = voice.next;
                for place in values.chunks_exact_mut(channels) {
                    place.fill(T::from_sample_(voice.next()));
                }
                // What is given now is heard a little later, and the last of it is waited for.
                let late = late.unwrap_or_default().as_micros() as u64;
                let micros = |count: u64| count * 1_000_000 / u64::from(speaker);
                far.at.store(micros(begins).saturating_sub(late), Relaxed);
                if micros(begins.saturating_sub(voice.count)) > late {
                    far.over.store(true, Relaxed);
                }
            },
            move |error| {
                if ends(&error) {
                    eprintln!("the speaker ended: {error}");
                    ended.over.store(true, Relaxed);
                }
            },
            None,
        )
        .map_err(mute)
}

/// A recording value by value, at the rate of a speaker, and silence after it.
struct Voice {
    sound: Arc<Samples>,
    rate: Rate,
    next: u64,
    count: u64,
}
impl Voice {
    fn new(sound: Arc<Samples>, speaker: u32, from: Duration) -> Self {
        let rate = Rate::new(sound.rate, speaker);
        Self {
            count: rate.count(sound.values.len() as u64),
            next: (from.as_secs_f64() * f64::from(speaker)) as u64,
            sound,
            rate,
        }
    }
    fn next(&mut self) -> f32 {
        let at = self.next;
        self.next += 1;
        if at >= self.count {
            return 0.;
        }
        self.rate.value(at, |at| {
            let at = usize::try_from(at).ok();
            let value = at.and_then(|at| self.sound.values.get(at));
            value.map_or(0., |value| f32::from(*value) / 32_768.)
        })
    }
}

/// What a model's voice answers, where it does not answer a WAV file.
fn mp3(bytes: &[u8]) -> Option<Samples> {
    let read = nanomp3::decode_all::<i16>(bytes);
    let channels = usize::from(read.channels?.num());
    let one = |values: &[i16]| {
        let sum: i32 = values.iter().map(|value| i32::from(*value)).sum();
        (sum / values.len() as i32) as i16
    };
    let values: Vec<i16> = read.samples.chunks_exact(channels).map(one).collect();
    (!values.is_empty()).then_some(Samples {
        rate: read.sample_rate,
        values,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_goes_on_from_where_it_was_and_ends_in_silence() {
        let values: Vec<i16> = (0..1_600).map(|at| at * 10).collect();
        let sound = Arc::new(Samples {
            rate: 16_000,
            values,
        });
        let mut voice = Voice::new(sound, 48_000, Duration::from_millis(50));
        assert_eq!((voice.next, voice.count), (2_400, 4_800));
        // The place of the 800th value of a hundred milliseconds, which is 8000.
        let value = voice.next() * 32_768.;
        assert!((value - 8_000.).abs() < 20., "{value}");
        while voice.next < voice.count {
            voice.next();
        }
        assert_eq!([voice.next(), voice.next()], [0., 0.]);
    }

    #[test]
    fn a_model_s_voice_is_read() {
        // A frame of MPEG 1, layer 3, 128 kbit/s, 44,100 a second, one channel, in which nothing is said.
        let mut frame = vec![0xff, 0xfb, 0x90, 0xc4];
        frame.resize(417, 0);
        let sound = Devices.read("audio/mpeg", &frame.repeat(20)).unwrap();
        assert_eq!(sound.rate, 44_100);
        assert_eq!(sound.values, vec![0; 20 * 1_152]);
        assert!(Devices.read("audio/mpeg", b"no sound at all").is_none());
        assert!(Devices.read("audio/ogg", &frame.repeat(20)).is_none());
    }

    /// Opens the speaker of this computer and gives it silence. Nobody hears it, but it is a real device, so it is
    /// run by hand: `cargo test -p ows-sound -- --ignored`.
    #[test]
    #[ignore = "opens the speaker of this computer"]
    fn a_speaker_plays_and_is_over() {
        let sound = Arc::new(Samples {
            rate: 16_000,
            values: vec![0; 8_000],
        });
        let mut opened = Devices.play(sound, Duration::from_millis(100));
        let wait = || std::thread::sleep(Duration::from_millis(20));
        let playing = loop {
            match opened.try_recv().unwrap() {
                Some(playing) => break playing.expect("there is a speaker"),
                None => wait(),
            }
        };
        let (began, mut at) = (std::time::Instant::now(), Duration::ZERO);
        while let Some(now) = playing.at() {
            assert!(now >= at && now <= Duration::from_millis(500), "{now:?}");
            assert!(began.elapsed() < Duration::from_secs(5), "it is never over");
            at = now;
            wait();
        }
        assert!(at > Duration::from_millis(300), "{at:?}");
    }
}
