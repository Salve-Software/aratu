//! A sea that is heard out of sight, a bell, and a film of the tide that plays while it is seen.

use std::f32::consts::TAU;

use aratu::components::{heading, list_row};
use aratu::media::{NowPlaying, Player, PlayerState, Sound, video};
use aratu::{Element, background, column, spawn};

use super::section;

const TIDE: &[u8] = include_bytes!("../assets/tide.mp4");
const RATE: u32 = 22_050;
const SEA_SECONDS: u32 = 24;
const WAVE_SECONDS: u32 = 8;
const BELL_SECONDS: u32 = 2;
const BELL_TONES: [(f32, f32); 3] = [(660.0, 0.5), (1_821.0, 0.2), (3_564.0, 0.1)];

pub(super) fn sound() -> Element {
    let (sea, bell) = (Player::empty(), Sound::new(bell()));
    sea.set_looping(true);
    sea.set_now_playing(NowPlaying::new("The sea").artist("Aratu Services"));
    let toggle = move || async move {
        if sea.duration().is_none() {
            sea.load(background(waves).await);
        }
        sea.toggle();
    };
    let rows = [
        list_row("Play the sea")
            .subtitle(move || describe(sea))
            .on_tap(move || spawn(toggle())),
        list_row("Ring a bell").on_tap(move || bell.play()),
    ];
    section("Sound", rows.map(Element::from))
}

pub(super) fn film() -> Element {
    let tide = video(Player::new(TIDE)).autoplay().radius(16.0);
    column()
        .gap(8.0)
        .child(heading("Film"))
        .child(column().accessibility_label("The tide").child(tide))
}

fn describe(sea: Player) -> String {
    match sea.state() {
        PlayerState::Playing => format!("{} seconds of it", sea.position().as_secs()),
        PlayerState::Failed(error) => error.to_string(),
        _ => "It goes on while another app is open".into(),
    }
}

fn waves() -> Vec<u8> {
    let (mut noise, mut water) = (1_u32, 0.0);
    wav(SEA_SECONDS, move |second| {
        noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        water += (noise as f32 / u32::MAX as f32 * 2.0 - 1.0 - water) * 0.08;
        water * (0.55 - 0.45 * (second / WAVE_SECONDS as f32 * TAU).cos())
    })
}

fn bell() -> Vec<u8> {
    wav(BELL_SECONDS, |second| {
        let tones = BELL_TONES.map(|(tone, loud)| (second * tone * TAU).sin() * loud);
        tones.iter().sum::<f32>() * (-3.0 * second).exp()
    })
}

fn wav(seconds: u32, mut sample_at: impl FnMut(f32) -> f32) -> Vec<u8> {
    let count = seconds * RATE;
    let (size, in_a_second) = (count * 2, RATE * 2);
    let mut file = Vec::with_capacity(44 + size as usize);
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + size).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    file.extend_from_slice(&RATE.to_le_bytes());
    file.extend_from_slice(&in_a_second.to_le_bytes());
    file.extend_from_slice(b"\x02\0\x10\0data");
    file.extend_from_slice(&size.to_le_bytes());
    for at in 0..count {
        let sample = sample_at(at as f32 / RATE as f32).clamp(-1.0, 1.0);
        let sample = (sample * f32::from(i16::MAX)) as i16;
        file.extend_from_slice(&sample.to_le_bytes());
    }
    file
}
