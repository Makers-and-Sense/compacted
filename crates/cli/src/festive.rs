//! Holiday art for `compacted` in a terminal: a picture on each screen, and an animation
//! with a progress bar while history is read. Plain text when stderr or stdout is not a
//! terminal, and no color when `NO_COLOR` is set.

use crossterm::{
    cursor, queue,
    style::{Color, Stylize},
    terminal::{self, ClearType},
};
use std::{
    io::{self, IsTerminal, Write},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};

fn colored() -> bool {
    std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
}

/// One character in a color named by a mask letter: g green, r red, y gold, w white, b brown,
/// c blue. Anything else keeps the terminal's color.
fn paint(out: &mut String, ch: char, mask: char, color: bool) {
    let c = match mask {
        'g' => Color::Green,
        'r' => Color::Red,
        'y' => Color::Yellow,
        'w' => Color::White,
        'b' => Color::DarkYellow,
        'c' => Color::Cyan,
        _ => {
            out.push(ch);
            return;
        }
    };
    if color && ch != ' ' {
        out.push_str(&ch.with(c).to_string());
    } else {
        out.push(ch);
    }
}

/// Art as lines with a same-shaped color mask.
fn draw(art: &[&str], mask: &[&str], color: bool) -> Vec<String> {
    art.iter()
        .zip(mask.iter().chain(std::iter::repeat(&"")))
        .map(|(line, m)| {
            let mut out = String::new();
            let mut m = m.chars();
            for ch in line.chars() {
                paint(&mut out, ch, m.next().unwrap_or(' '), color);
            }
            out
        })
        .collect()
}

/// The pictures that head each screen.
#[derive(Clone, Copy)]
pub(super) enum Art {
    Mug,
    Present,
    Sleigh,
    Envelope,
    Snowman,
    Cane,
}

/// A picture and its color mask, line for line.
fn pieces(which: Art) -> (&'static [&'static str], &'static [&'static str]) {
    match which {
        Art::Mug => (
            &[
                "      ( (  (",
                "       ) )  )",
                "    .-------.",
                "    |~~~~~~~|--.",
                "    |  * *  |  |",
                "    |   *   |--'",
                "    '-------'",
            ],
            &[
                "      w w  w",
                "       w w  w",
                "    rrrrrrrrr",
                "    rbbbbbbbrrrr",
                "    r  w w  r  r",
                "    r   w   rrrr",
                "    rrrrrrrrr",
            ],
        ),
        Art::Present => (
            &[
                "      \\  /",
                "   ____\\/____",
                "  |    ||    |",
                "  |____||____|",
                "  |    ||    |",
                "  |____||____|",
            ],
            &[
                "      r  r",
                "   ggggrrgggg",
                "  g    rr    g",
                "  gggggrrggggg",
                "  g    rr    g",
                "  gggggrrggggg",
            ],
        ),
        Art::Sleigh => (
            &[
                "   *            .        *",
                "     Y Y    _______",
                "     (oo)__/  ~~  /    .",
                "      ^^  ^^ \\___/",
            ],
            &[
                "   y            w        y",
                "     bbb    rrrrrrr",
                "     bbbbbbrrryyrrr    w",
                "      bb  bb rrrrr",
            ],
        ),
        Art::Envelope => (
            &[
                "   .-------------.",
                "   |\\    * *    /|",
                "   | \\_________/ |",
                "   |             |",
                "   '-------------'",
            ],
            &[
                "   wwwwwwwwwwwwwww",
                "   ww    r r    ww",
                "   w wwwwwwwwwww w",
                "   w             w",
                "   wwwwwwwwwwwwwww",
            ],
        ),
        Art::Snowman => (
            &[
                "      _===_",
                "      (o o)",
                "    --( : )--",
                "     (  :  )",
                "    ~~~~~~~~~",
            ],
            &[
                "      rrrrr",
                "      wwwww",
                "    bbwwwwwbb",
                "     wwwwwww",
                "    ccccccccc",
            ],
        ),
        Art::Cane => (
            &[
                "     .--.",
                "    / .-.\\    *",
                "    | | ||",
                "      | ||  *",
                "      |_||",
            ],
            &[
                "     rwrw",
                "    w rwrw    y",
                "    r w rw",
                "      w rw  y",
                "      rwrw",
            ],
        ),
    }
}

/// A screen's picture, indented, ending in a blank line; nothing when stdout is not a terminal.
pub(super) fn art(which: Art) -> String {
    if !io::stdout().is_terminal() {
        return String::new();
    }
    let (art, mask) = pieces(which);
    let color = colored();
    let mut out = String::from("\n");
    for line in draw(art, mask, color) {
        out.push_str("  ");
        out.push_str(&line);
        out.push('\n');
    }
    out.push('\n');
    out
}

const WIDTH: usize = 50;
const HEIGHT: usize = 7;

/// A small deterministic generator, so each frame needs no allocation or crate.
fn hash(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    x ^ (x >> 33)
}

/// The scenes the animation can play; each run picks one.
#[derive(Clone, Copy)]
enum Scene {
    Cabin,
    Lights,
    Sleigh,
    Snowman,
}

/// Snow drifting down over whatever is already drawn, without covering it or falling inside it.
fn snow(rows: &mut [Vec<(char, char)>], t: u64, flakes: u64) {
    for i in 0..flakes {
        let x = (hash(i) % WIDTH as u64) as usize;
        let speed = 1 + hash(i ^ 0x5eed) % 3;
        let y = ((hash(i * 7) + t * speed / 3) % HEIGHT as u64) as usize;
        let drift = ((t / 4 + i) % 3) as usize;
        let x = (x + drift) % WIDTH;
        if rows[y][x] == (' ', ' ') {
            rows[y][x] = (if i % 3 == 0 { '*' } else { '.' }, 'w');
        }
    }
}

/// Copy art into the frame. A space with a mask letter is solid: snow does not fall through it.
fn place(rows: &mut [Vec<(char, char)>], x: isize, y: usize, art: &[&str], mask: &[&str]) {
    for (dy, (line, m)) in art.iter().zip(mask).enumerate() {
        let mut m = m.chars();
        for (dx, ch) in line.chars().enumerate() {
            let c = m.next().unwrap_or(' ');
            let at = x + dx as isize;
            if (ch != ' ' || c != ' ') && (0..WIDTH as isize).contains(&at) && y + dy < HEIGHT {
                rows[y + dy][at as usize] = (ch, c);
            }
        }
    }
}

fn frame(scene: Scene, t: u64) -> Vec<Vec<(char, char)>> {
    let mut rows = vec![vec![(' ', ' '); WIDTH]; HEIGHT];
    match scene {
        Scene::Cabin => {
            place(
                &mut rows,
                14,
                1,
                &[
                    "      /\\      _",
                    "     /  \\____| |",
                    "    /        \\ |",
                    "   /__________\\|",
                    "   | [] [] |  ||",
                    "~~~~~~~~~~~~~~~~~~~~~~",
                ],
                &[
                    "      rr      b",
                    "     rrrrrrrrbb",
                    "    rrrrrrrrrrrb",
                    "   rrrrrrrrrrrrb",
                    "   byyybyyybbbbb",
                    "wwwwwwwwwwwwwwwwwwwwww",
                ],
            );
            // Smoke curling from the chimney.
            let puff = ["  ~", " ~ ", "~  "][(t / 3 % 3) as usize];
            place(&mut rows, 28, 0, &[puff], &["www"]);
            snow(&mut rows, t, 26);
        }
        Scene::Lights => {
            // A string of lights swagged across the frame, twinkling, with snow behind.
            const SWAG: [&str; 3] = ["-.            .-", "  '-.      .-'  ", "     '-__-'     "];
            const BULBS: [(usize, usize); 4] = [(0, 1), (3, 2), (8, 3), (12, 2)];
            const COLORS: [char; 4] = ['r', 'y', 'g', 'c'];
            for (dy, line) in SWAG.iter().enumerate() {
                for (x, cell) in rows[1 + dy].iter_mut().enumerate() {
                    let ch = line.as_bytes()[x % 16] as char;
                    if ch != ' ' {
                        *cell = (ch, 'g');
                    }
                }
            }
            for (k, &(bx, by)) in BULBS.iter().enumerate() {
                for (x, cell) in rows[1 + by].iter_mut().enumerate() {
                    if x % 16 == bx {
                        let n = x / 16 * 4 + k;
                        let lit = !hash(n as u64 * 7 + t / 3).is_multiple_of(5);
                        let color = COLORS[(n + (t / 6) as usize) % 4];
                        *cell = (if lit { 'o' } else { '.' }, color);
                    }
                }
            }
            snow(&mut rows, t, 18);
        }
        Scene::Sleigh => {
            for i in 0..12u64 {
                let x = (hash(i * 13) % WIDTH as u64) as usize;
                let y = (hash(i * 17) % 3) as usize;
                let on = !(t / 2 + i).is_multiple_of(5);
                rows[y][x] = (if on { '*' } else { '.' }, 'y');
            }
            let span = WIDTH as isize + 24;
            let x = WIDTH as isize - (t as isize % span);
            place(
                &mut rows,
                x,
                2,
                &[" Y Y    _______", " (oo)__/  ~~  /", "  ^^  ^^ \\___/"],
                &[" bbb    rrrrrrr", " bbbbbbrrryyrrr", "  bb  bb rrrrr"],
            );
            place(
                &mut rows,
                0,
                5,
                &[
                    "   _/\\_      __/\\__        _/\\_     ___/\\___   ",
                    "__|_[]_|____|_[]__|______|_[]_|___|__[]__|____",
                ],
                &[
                    "   rrrr      rrrrrr        rrrr     rrrrrrrr   ",
                    "wwbbyybbwwwwbbyybbbwwwwwwbbyybbwwwbbbyybbbwwww",
                ],
            );
        }
        Scene::Snowman => {
            let wave = if (t / 4).is_multiple_of(2) { "\\" } else { "_" };
            place(
                &mut rows,
                17,
                1,
                &[
                    "  _===_",
                    "  (o o)",
                    &format!("{wave}-( : )--"),
                    " (  :  )",
                    "(   :   )",
                ],
                &["  rrrrr", "  wwwww", "bbwwwwwbb", " wwwwwww", "wwwwwwwww"],
            );
            place(
                &mut rows,
                0,
                6,
                &["~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~"],
                &["wwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwww"],
            );
            snow(&mut rows, t, 30);
        }
    }
    rows
}

/// Progress in units of expected time: finished steps, the current step's share and how far
/// into it the work is.
struct State {
    done: f64,
    weight: f64,
    within: f64,
    total: f64,
    label: String,
}

/// The animation and progress bar on stderr. Dropping it stops the animation and clears it.
pub(super) struct Show {
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Show {
    /// Start a show whose steps' weights add up to `total`. Without a terminal it only prints
    /// phase labels.
    pub(super) fn start(total: f64) -> Self {
        let state = Arc::new(Mutex::new(State {
            done: 0.,
            weight: 0.,
            within: 0.,
            total: total.max(1.),
            label: String::new(),
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = (io::stderr().is_terminal() && io::stdout().is_terminal()).then(|| {
            let (state, stop) = (state.clone(), stop.clone());
            std::thread::spawn(move || play(&state, &stop))
        });
        Self {
            state,
            stop,
            thread,
        }
    }

    /// True when there is no animation, so progress goes out as plain lines.
    pub(super) fn quiet(&self) -> bool {
        self.thread.is_none()
    }

    /// Begin a step of `weight` that is worth a line of its own when there is no terminal.
    pub(super) fn phase(&self, label: impl Into<String>, weight: f64) {
        let label = label.into();
        if self.thread.is_none() {
            eprintln!("{label}…");
        }
        self.step(label, weight);
    }

    /// Begin a step of `weight` that only the animation shows.
    pub(super) fn step(&self, label: impl Into<String>, weight: f64) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        s.done += s.weight;
        s.weight = weight;
        s.within = 0.;
        s.label = label.into();
    }

    /// How far into the current step the work is, from 0 to 1, with a new label.
    pub(super) fn within(&self, share: f64, label: impl Into<String>) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        s.within = share.clamp(0., 1.);
        s.label = label.into();
    }
}

impl Drop for Show {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn play(state: &Mutex<State>, stop: &AtomicBool) {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos() as u64)
        ^ u64::from(std::process::id());
    let scene =
        [Scene::Cabin, Scene::Lights, Scene::Sleigh, Scene::Snowman][(hash(seed) % 4) as usize];
    let color = colored();
    let mut err = io::stderr();
    let mut drawn = 0u16;
    let mut t = 0u64;
    loop {
        let done = stop.load(Ordering::Relaxed);
        let width = terminal::size().map_or(80, |(w, _)| w as usize);
        let (share, label) = {
            let s = state.lock().unwrap_or_else(|e| e.into_inner());
            (
                ((s.done + s.weight * s.within) / s.total).min(1.),
                s.label.clone(),
            )
        };
        let mut lines = Vec::with_capacity(HEIGHT + 2);
        if !done {
            // Narrow terminals get the bar alone, so nothing wraps and the redraw stays aligned.
            if width > WIDTH + 4 {
                for row in frame(scene, t) {
                    let mut line = String::from("  ");
                    for (ch, mask) in row {
                        paint(&mut line, ch, mask, color);
                    }
                    lines.push(line);
                }
                lines.push(String::new());
            }
            let filled = (share * 24.) as usize;
            let bar = format!("{}{}", "█".repeat(filled), "░".repeat(24 - filled));
            let bar = if color { bar.green().to_string() } else { bar };
            let pct = (share * 100.) as usize;
            let room = width.saturating_sub(40);
            let label: String = label.chars().take(room).collect();
            lines.push(format!("  {bar} {pct:>3}%  {label}…"));
        }
        if drawn > 0 {
            let _ = queue!(err, cursor::MoveUp(drawn), cursor::MoveToColumn(0));
        }
        let _ = queue!(err, terminal::Clear(ClearType::FromCursorDown));
        for line in &lines {
            let _ = write!(err, "{line}\r\n");
        }
        let _ = err.flush();
        drawn = lines.len() as u16;
        if done {
            return;
        }
        t += 1;
        std::thread::sleep(Duration::from_millis(110));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_match_their_pictures_and_scenes_fit() {
        for which in [
            Art::Mug,
            Art::Present,
            Art::Sleigh,
            Art::Envelope,
            Art::Snowman,
            Art::Cane,
        ] {
            let (art, mask) = pieces(which);
            assert_eq!(art.len(), mask.len());
            for (a, m) in art.iter().zip(mask) {
                assert_eq!(a.chars().count(), m.chars().count(), "{a:?} / {m:?}");
            }
        }
        for scene in [Scene::Cabin, Scene::Lights, Scene::Sleigh, Scene::Snowman] {
            for t in 0..200 {
                let rows = frame(scene, t);
                assert!(rows.len() == HEIGHT && rows.iter().all(|r| r.len() == WIDTH));
            }
        }
    }
}
