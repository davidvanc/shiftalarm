//! Het belgeluid. Op Windows maakt de app zelf de toon; op Android komt dat later via
//! het systeem (een gewone wekkerbeltoon), en tot dan is de bel daar stil.

#[cfg(windows)]
mod imp {
    use rodio::buffer::SamplesBuffer;
    use rodio::{OutputStream, Sink, Source};

    const RATE: u32 = 44_100;

    pub struct Bell {
        _stream: OutputStream,
        sink: Sink,
    }

    fn tone(samples: &mut Vec<f32>, seconds: f32, freq: f32) {
        let n = (seconds * RATE as f32) as usize;
        // 5 ms in- en uitfaden, anders klikt elke piep.
        let fade = (0.005 * RATE as f32) as usize;
        for i in 0..n {
            let t = i as f32 / RATE as f32;
            let envelope = (i.min(n - 1 - i) as f32 / fade as f32).min(1.0);
            samples.push((t * freq * std::f32::consts::TAU).sin() * 0.5 * envelope);
        }
    }

    fn rest(samples: &mut Vec<f32>, seconds: f32) {
        samples.extend(std::iter::repeat_n(0.0, (seconds * RATE as f32) as usize));
    }

    /// Drie korte piepen en een pauze: ongeveer een seconde, en dat steeds opnieuw.
    fn pattern() -> Vec<f32> {
        let mut samples = Vec::with_capacity(RATE as usize);
        tone(&mut samples, 0.14, 880.0);
        rest(&mut samples, 0.08);
        tone(&mut samples, 0.14, 880.0);
        rest(&mut samples, 0.08);
        tone(&mut samples, 0.14, 1175.0);
        rest(&mut samples, 0.5);
        samples
    }

    impl Bell {
        /// Begint te bellen. `None` als er geen geluidsuitgang is.
        pub fn start() -> Option<Bell> {
            let (stream, handle) = OutputStream::try_default().ok()?;
            let sink = Sink::try_new(&handle).ok()?;
            sink.set_volume(0.25);
            sink.append(SamplesBuffer::new(1, RATE, pattern()).repeat_infinite());
            Some(Bell { _stream: stream, sink })
        }

        pub fn set_volume(&self, volume: f32) {
            self.sink.set_volume(volume);
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub struct Bell;

    impl Bell {
        pub fn start() -> Option<Bell> {
            None
        }

        pub fn set_volume(&self, _volume: f32) {}
    }
}

pub use imp::Bell;
