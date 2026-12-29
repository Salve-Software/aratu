//! Apps that are taped in real time, with all that comes from other threads and from a server, and are played
//! again.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

use aratu_image::encode_png;
use aratu_shell::{Error, Input, Key, Modifiers, Pointer};

use crate::headless::live::{Lived, tape_live};
use crate::{
    Config, Date, Element, Image, ImageSource, Replay, Spring, Stack, Transition, after, animate,
    background, column, fetch, image, listen, local_time, locale, repeat, row, run, saved, scroll,
    show, signal, spawn, stack, text, text_input,
};

struct Random(u64);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % end.max(1)
    }
}

fn png(side: u32, shade: u8) -> Vec<u8> {
    let texels = [shade, 90, 200, 255].repeat((side * side) as usize);
    encode_png(&Image::new(side, side, texels).expect("its texels"))
}

// Answers late, and another time each time, a part of the body after the other.
fn answer(mut stream: TcpStream, mut random: Random) -> std::io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let asked = lines.next().transpose()?.unwrap_or_default();
    while lines
        .next()
        .transpose()?
        .is_some_and(|line| !line.is_empty())
    {}
    let path = asked.split(' ').nth(1).unwrap_or_default();
    let number = path.rsplit('/').next().unwrap_or_default();
    let body = if path.starts_with("/image") {
        png(48, number.parse().unwrap_or(7))
    } else {
        let count = 20 + random.below(5);
        let lines = (0..count).map(|line| format!("{path} {line}"));
        lines.collect::<Vec<_>>().join("\n").into_bytes()
    };
    thread::sleep(Duration::from_millis(random.below(120) as u64));
    let status = if random.below(9) == 0 {
        "404 None"
    } else {
        "200 OK"
    };
    let length = body.len();
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
    )?;
    for part in body.chunks(1 + random.below(300)) {
        stream.write_all(part)?;
        stream.flush()?;
        if random.below(3) == 0 {
            thread::sleep(Duration::from_micros(random.below(3_000) as u64));
        }
    }
    Ok(())
}

fn serve(seed: u64) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = listener.local_addr().expect("its address");
    thread::spawn(move || {
        for (at, stream) in listener.incoming().map_while(Result::ok).enumerate() {
            let random = Random(seed + 77 * at as u64 + 1);
            thread::spawn(move || answer(stream, random));
        }
    });
    format!("http://{address}")
}

fn slow_sum(from: u64, rest: u64) -> u64 {
    thread::sleep(Duration::from_millis(rest));
    (0..from).sum()
}

fn home(server: String, screens: Stack<usize>) -> Element {
    let (sums, lines, answers) = (signal(Vec::new()), signal(0), signal(Vec::new()));
    let (turn, words) = (signal(0.0), saved("words", String::new()));
    repeat(turn, 1.0, 0.9);
    let heard = signal(0);
    let progress = listen(move |step: u32| heard.update(|heard| *heard += step));
    thread::spawn(move || {
        let mut random = Random(u64::from(std::process::id()));
        for step in 1..40 {
            thread::sleep(Duration::from_millis(random.below(60) as u64));
            progress.send(step);
        }
    });
    let ask = {
        let server = server.clone();
        move || {
            let url = format!("{server}/text/{}", answers.with(Vec::len));
            spawn(async move {
                let said = match fetch(url).stream().await {
                    Ok(mut stream) => {
                        while let Ok(Some(_)) = stream.line().await {
                            lines.update(|lines| *lines += 1);
                        }
                        format!("answered {}", stream.status)
                    }
                    Err(error) => error.to_string(),
                };
                answers.update(|answers| answers.push(said));
            });
            spawn(async move {
                let count = sums.with_untracked(Vec::len) as u64;
                let rest = Random(count + 5).below(40) as u64;
                let jobs = [1_000, 2_000].map(|n| background(move || slow_sum(n + count, rest)));
                for job in jobs {
                    let sum = job.await;
                    sums.update(|sums| sums.push(sum));
                }
                after(Duration::from_millis(90), move || {
                    sums.update(|sums| sums.push(0));
                });
            });
        }
    };
    let picture = move |at: usize| {
        let url = ImageSource::url(format!("{server}/image/{at}"));
        let open = move || screens.push(at);
        row()
            .padding(6.0)
            .gap(8.0)
            .on_tap(open)
            .child(image(url).width(48.0).height(48.0).radius(8.0))
            .child(text(format!("Row {at}")))
    };
    let told = move || {
        let day = Date::today();
        let time = local_time();
        format!(
            "{day} {}:{:02}:{:02} {}",
            time.hour,
            time.minute,
            time.second,
            locale().tag
        )
    };
    let sum = move || {
        format!(
            "{:?} and {} lines, {:?}",
            sums.get(),
            lines.get(),
            answers.get()
        )
    };
    column()
        .fill()
        .child(text(told))
        .child(text(sum))
        .child(text(move || format!("heard {}", heard.get())))
        .child(
            row()
                .width(20.0)
                .height(20.0)
                .rotation(move || turn.get() * 6.0),
        )
        .child(text("Ask").on_tap(ask))
        .child(
            text_input(words)
                .placeholder("Words")
                .on_submit(move |_| words.set(String::new())),
        )
        .child(text(move || format!("{} letters", words.with(String::len))))
        .child(scroll().flex(1.0).children((0..60).map(picture)))
}

fn page(at: usize, screens: Stack<usize>) -> Element {
    let is_open = signal(false);
    let size = signal(40.0);
    let more = move || {
        is_open.update(|is_open| *is_open = !*is_open);
        animate(
            size,
            if is_open.get_untracked() { 160.0 } else { 40.0 },
            Spring::new(3.0, 0.7),
        );
    };
    column()
        .fill()
        .padding(20.0)
        .child(text("Back").on_tap(move || screens.pop()))
        .child(text(format!("Page {at}")).on_tap(more))
        .child(row().width(move || size.get()).height(30.0))
        .child(show(is_open, || {
            text("More").transition(Transition::fade())
        }))
}

fn app(server: String) -> impl Fn() -> Result<(), Error> + Clone + 'static {
    move || {
        let server = server.clone();
        run(Config::default(), move || {
            let screens = Stack::saved("screens", usize::MAX);
            stack(screens, move |screen| match screen {
                usize::MAX => home(server.clone(), screens),
                at => page(at, screens),
            })
        })
    }
}

const WIDTH: usize = 390;
const HEIGHT: usize = 700;

fn script(random: &mut Random, length: Duration) -> Vec<(Duration, Input)> {
    let (mut script, mut at) = (Vec::new(), Duration::from_millis(80));
    let pointer = Pointer::Touch(1);
    while at + Duration::from_millis(500) < length {
        let [x, y] = [random.below(WIDTH) as f32, random.below(HEIGHT) as f32];
        match random.below(7) {
            0 => script.push((at, Input::Text(["a", "é", "word "][random.below(3)].into()))),
            1 => {
                let key = [Key::Enter, Key::Backspace, Key::Escape][random.below(3)];
                let modifiers = Modifiers::default();
                script.push((at, Input::Key { key, modifiers }));
            }
            2 => {
                let (dx, dy) = (0.0, random.below(200) as f32 - 100.0);
                script.push((at, Input::Scroll { x, y, dx, dy }));
            }
            kind => {
                let is_tap = kind > 4;
                let y = if kind == 6 { y / 5.0 } else { y };
                let to = if is_tap {
                    y
                } else {
                    random.below(HEIGHT) as f32
                };
                script.push((at, Input::Down { x, y, pointer }));
                let steps = if is_tap { 1 } else { 5 + random.below(15) };
                for step in 1..=steps {
                    at += Duration::from_micros(8_333);
                    let y = y + (to - y) * step as f32 / steps as f32;
                    script.push((at, Input::Move { x, y, pointer }));
                }
                script.push((at, Input::Up { x, y: to, pointer }));
            }
        }
        at += Duration::from_millis(20 + random.below(300) as u64);
    }
    script
}

fn number_of(name: &str) -> Option<u64> {
    std::env::var(name).ok()?.parse().ok()
}

#[test]
fn an_app_with_servers_and_threads_is_played_as_it_was() {
    let seed = number_of("SEED").unwrap_or(7);
    let length = Duration::from_secs(number_of("SECONDS").unwrap_or(3));
    let app = app(serve(seed));
    let script = script(&mut Random(seed * 1_000 + 1), length);
    let size = [WIDTH as f32, HEIGHT as f32];
    let Lived { tape, read, .. } = tape_live(size, script, length, app.clone());
    let mut replay = Replay::of(&tape, app).expect("a tape");
    replay.play();
    let differs = replay.difference().cloned();
    let (calls, arrivals) = (replay.calls(), replay.arrivals());
    println!(
        "{calls} calls, {arrivals} arrivals, {} bytes, differs at {differs:?}",
        tape.len()
    );
    let again = replay.elements().into_iter();
    let again: Vec<String> = again
        .map(|element| format!("{} {}", element.label, element.value))
        .collect();
    assert_eq!(again, read);
    assert_eq!(differs, None);
}
