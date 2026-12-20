//! Short procedural effects, synthesized once and shared across playbacks.
use super::game::Game;
use kira::{
    manager::{backend::DefaultBackend, AudioManager, AudioManagerSettings},
    sound::static_sound::{StaticSoundData, StaticSoundHandle},
    Frame,
};

fn clip(ms: u32, mut sample: impl FnMut(f32, f32) -> Frame) -> StaticSoundData {
    let mut seed = 0xf05d_1273_u32;
    let frames = (0..ms * 24)
        .map(|i| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let noise = seed as f32 * (2.0 / u32::MAX as f32) - 1.0;
            let edge = i.min(ms * 24 - 1 - i).min(32) as f32 / 32.0;
            sample(i as f32 / 24_000.0, noise) * edge
        })
        .collect();
    StaticSoundData {
        sample_rate: 24_000,
        frames,
        settings: Default::default(),
        slice: None,
    }
}

struct Mixer {
    device: AudioManager<DefaultBackend>,
    rain: StaticSoundData,
    ambient: Option<StaticSoundHandle>,
    effects: [StaticSoundData; 4],
    previous: [f32; 4],
}

pub struct Sound(Option<Mixer>);

impl Sound {
    pub fn new() -> Self {
        let Ok(device) = AudioManager::<DefaultBackend>::new(AudioManagerSettings::default())
        else {
            return Self(None);
        };
        // Filtered air noise with sparse droplets and a short stereo delay.
        let (mut wind, mut mist, mut drip) = (0.0, 0.0, 0.0);
        let mut delay = [0.0; 173];
        let mut tap = 0;
        let rain = clip(4100, |_, noise| {
            wind += (noise - wind) * 0.012;
            mist += (noise - mist) * 0.32;
            drip = if noise > 0.998 { 0.065 } else { drip * 0.982 };
            let left = wind * 0.12 + mist * 0.032 + noise * drip;
            let right = delay[tap] * 0.8 + left * 0.2;
            delay[tap] = left;
            tap = (tap + 1) % delay.len();
            Frame::new(left, right)
        })
        .loop_region(..);
        let pulse = clip(205, |t, n| {
            let sweep = 415.0 * t + 51.0 * (1.0 - (-72.0 * t).exp());
            Frame::from_mono(0.22 * sweep.sin() * (-23.0 * t).exp() + n * 0.13 * (-54.0 * t).exp())
        });
        let impact = clip(180, |t, n| {
            let ring = (10610.0 * t).sin() + 0.58 * (17940.0 * t).sin();
            Frame::from_mono(0.085 * ring * (-30.0 * t).exp() + n * 0.16 * (-112.0 * t).exp())
        });
        let mut low = 0.0;
        let damage = clip(320, |t, n| {
            low += (n - low) * 0.08;
            Frame::from_mono((0.55 * low + 0.19 * (398.0 * t).sin()) * (-15.0 * t).exp())
        });
        // The exit interlock vents, then clicks open.
        let release = clip(670, |t, n| {
            let latch = (-85.0 * (t - 0.48).abs()).exp();
            Frame::from_mono(n * (0.105 * (-5.0 * t).exp() + 0.18 * latch))
        });
        Self(Some(Mixer {
            device,
            rain,
            ambient: None,
            effects: [pulse, impact, damage, release],
            previous: [0.0; 4],
        }))
    }

    pub fn update(&mut self, game: &Game, paused: bool) {
        let Some(m) = &mut self.0 else {
            return;
        };
        if paused || game.won || game.health <= 0.0 {
            if let Some(mut handle) = m.ambient.take() {
                handle.stop(Default::default());
            }
        } else if m.ambient.is_none() {
            m.ambient = m.device.play(m.rain.clone()).ok();
        }
        // Each signal decays between events. Detect only its rising edge.
        let now = [
            game.pulse,
            game.hit,
            game.damage,
            u8::from(game.bots.is_empty()) as f32,
        ];
        for (i, level) in now.iter().enumerate() {
            if !paused && *level > m.previous[i] {
                let _ = m.device.play(m.effects[i].clone());
            }
        }
        m.previous = now;
    }
}
