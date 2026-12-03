//! Cart PNGs: a cart's name, author, credits and code hidden in the low two bits of each
//! pixel's red, green and blue on a 320×420 cartridge label, as the player's **Save cart** and
//! **Load cart** read and write them (`cart/player.js`, "cart PNG"). The player draws the cart's
//! screen on the label; this draws a plain label, as the CLI cannot run a cart.
use compacted::player::Credit;
use std::io::{Read, Write};

pub const CW: usize = 320;
pub const CH: usize = 420;
const MAGIC: &[u8] = b"CMPCT1";
/// Longest code compacted.dev takes, in bytes.
pub const MAX_CODE: usize = 64 * 1024;
const MAX_NAME: usize = 60;
const MAX_CREDITS: usize = 20;

const PAL: [u32; 16] = [
    0x000000, 0x1d2b53, 0x7e2553, 0x008751, 0xab5236, 0x5f574f, 0xc2c3c7, 0xfff1e8, 0xff004d,
    0xffa300, 0xffec27, 0x00e436, 0x29adff, 0x83769c, 0xff77a8, 0xffccaa,
];
const BG: u32 = 0x0f1020;
const SHELL: u32 = 0x3a3b5c;
const GROOVE: u32 = 0x2a2b45;

/// A cart, as the player and compacted.dev hold it.
#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Cart {
    pub name: String,
    pub author: String,
    pub forked_from: Vec<Credit>,
    pub code: String,
}

/// Why compacted.dev would refuse this cart, if it would.
pub fn check(c: &Cart) -> Result<(), String> {
    let label = |s: &str| {
        !s.trim().is_empty() && s.chars().count() <= MAX_NAME && !s.chars().any(char::is_control)
    };
    if !label(&c.name) || !label(&c.author) {
        return Err(
            "A cart needs a name and an author of up to 60 characters, without control characters."
                .into(),
        );
    }
    if c.forked_from.len() > MAX_CREDITS
        || !c
            .forked_from
            .iter()
            .all(|x| label(&x.name) && label(&x.author))
    {
        return Err("A cart carries at most 20 credits, each with a name and an author of up to 60 characters.".into());
    }
    if c.code.trim().is_empty() || c.code.len() > MAX_CODE {
        return Err(format!(
            "A cart's code must be at most 64 KiB; this is {} bytes.",
            c.code.len()
        ));
    }
    Ok(())
}

/// A 3×5 glyph: five rows of three bits, as the runtime draws text.
fn glyph(c: char) -> &'static str {
    const GLYPHS: &[(char, &str)] = &[
        ('0', "75557"),
        ('1', "26227"),
        ('2', "71747"),
        ('3', "71317"),
        ('4', "55711"),
        ('5', "74717"),
        ('6', "74757"),
        ('7', "71111"),
        ('8', "75757"),
        ('9', "75717"),
        ('A', "25755"),
        ('B', "65656"),
        ('C', "34443"),
        ('D', "65556"),
        ('E', "74647"),
        ('F', "74644"),
        ('G', "34553"),
        ('H', "55755"),
        ('I', "72227"),
        ('J', "11152"),
        ('K', "55655"),
        ('L', "44447"),
        ('M', "57755"),
        ('N', "65555"),
        ('O', "25552"),
        ('P', "65644"),
        ('Q', "25563"),
        ('R', "65655"),
        ('S', "34216"),
        ('T', "72222"),
        ('U', "55553"),
        ('V', "55522"),
        ('W', "55775"),
        ('X', "55255"),
        ('Y', "55222"),
        ('Z', "71247"),
        (' ', "00000"),
        ('.', "00002"),
        (',', "00024"),
        (':', "02020"),
        ('-', "00700"),
        ('+', "02720"),
        ('%', "51245"),
        ('/', "11244"),
        ('\'', "22000"),
        ('!', "22202"),
        ('?', "71302"),
        ('(', "12221"),
        (')', "42224"),
        ('#', "57575"),
        ('@', "25543"),
        ('&', "25253"),
        ('*', "52500"),
        ('_', "00007"),
        ('<', "12421"),
        ('>', "42124"),
        ('=', "07070"),
        ('×', "05250"),
        ('·', "00200"),
        ('"', "55000"),
        ('→', "46764"),
        ('←', "13731"),
        (';', "02024"),
        ('[', "64446"),
        (']', "31113"),
        ('|', "22222"),
        ('~', "00360"),
        ('^', "25000"),
        ('$', "36236"),
        ('…', "00005"),
        ('—', "00700"),
        ('–', "00700"),
        ('’', "22000"),
        ('‘', "22000"),
        ('“', "55000"),
        ('”', "55000"),
        ('♥', "57720"),
        ('★', "27752"),
    ];
    GLYPHS
        .iter()
        .find(|(k, _)| *k == c)
        .or_else(|| GLYPHS.iter().find(|(k, _)| *k == '?'))
        .map_or("00000", |g| g.1)
}

struct Canvas(Vec<u32>);

impl Canvas {
    fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, c: u32) {
        for yy in y..(y + h).min(CH) {
            for xx in x..(x + w).min(CW) {
                self.0[yy * CW + xx] = c;
            }
        }
    }

    /// Text in the cart font, upper case, `scale` pixels a dot. Returns the width drawn.
    fn text(&mut self, s: &str, x: usize, y: usize, scale: usize, c: u32) -> usize {
        let mut at = x;
        for ch in s.to_uppercase().chars() {
            let g = glyph(ch).as_bytes();
            for (r, bits) in g.iter().enumerate() {
                let bits = bits - b'0';
                for b in 0..3 {
                    if bits & (4 >> b) != 0 {
                        self.fill(at + b * scale, y + r * scale, scale, scale, c);
                    }
                }
            }
            at += 4 * scale;
        }
        at - x
    }
}

/// Text cut to fit `width` pixels at `scale`, with an ellipsis when cut.
fn fit(s: &str, width: usize, scale: usize) -> String {
    let most = (width + scale) / (4 * scale);
    if s.chars().count() <= most {
        return s.to_owned();
    }
    s.chars()
        .take(most.saturating_sub(1))
        .chain(['…'])
        .collect()
}

/// The plain label: a cartridge with the name on its screen, and the name, author and the cart
/// it remixes below, in the cart palette and font.
fn label(c: &Cart) -> Canvas {
    let mut g = Canvas(vec![BG; CW * CH]);
    // The shell, its corners cut, a larger cut at the bottom right.
    g.fill(8, 12, CW - 16, CH - 24, SHELL);
    g.fill(12, 8, CW - 24, CH - 16, SHELL);
    g.fill(CW - 40, CH - 20, 40, 20, BG);
    for i in 0..28 {
        g.fill(CW - 40 + i, CH - 48 + i, 40 - i, 1, BG);
    }
    for i in 0..7 {
        g.fill(40 + i * 36, 18, 20, 6, GROOVE);
    }
    g.fill(22, 40, CW - 44, 292, PAL[7]);
    g.fill(22, 40, CW - 44, 26, PAL[2]);
    g.text("COMPACTED", 32, 46, 3, PAL[10]);
    // The screen: the cart's name, large, on the console's blue.
    g.fill(32, 76, 256, 144, PAL[1]);
    for x in (40..280).step_by(8) {
        g.fill(x, 84, 4, 2, PAL[14]);
        g.fill(x, 210, 4, 2, PAL[14]);
    }
    let big = fit(&c.name, 232, 4);
    let w = big.chars().count() * 16 - 4;
    g.text(&big, 32 + (256 - w.min(256)) / 2, 128, 4, PAL[10]);
    let hint = "DROP ME ON A PLAYER";
    g.text(hint, 32 + (256 - (hint.len() * 8 - 2)) / 2, 172, 2, PAL[6]);
    g.text(&fit(&c.name, 256, 2), 32, 234, 2, PAL[1]);
    g.text(
        &fit(&format!("by {}", c.author), 256, 2),
        32,
        254,
        2,
        PAL[5],
    );
    if let Some(p) = c.forked_from.last() {
        g.text(
            &fit(&format!("remix of {}", p.name), 256, 2),
            32,
            274,
            2,
            PAL[5],
        );
    }
    g.text("compacted.dev", 32, 308, 2, PAL[2]);
    g
}

fn deflate(bytes: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    e.write_all(bytes).expect("in memory");
    e.finish().expect("in memory")
}

/// The cart as a PNG the player loads.
pub fn encode(c: &Cart) -> Result<Vec<u8>, String> {
    check(c)?;
    let body = deflate(&serde_json::to_vec(c).expect("cart"));
    let mut bytes = MAGIC.to_vec();
    bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
    bytes.extend_from_slice(&body);
    if bytes.len() * 4 > CW * CH * 3 {
        return Err("This cart is too big for its label.".into());
    }
    let mut rgba: Vec<u8> = label(c)
        .0
        .iter()
        .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255])
        .collect();
    let mut ch = 0;
    for b in bytes {
        for sh in [6, 4, 2, 0] {
            if ch % 4 == 3 {
                ch += 1;
            }
            rgba[ch] = (rgba[ch] & 0xfc) | ((b >> sh) & 3);
            ch += 1;
        }
    }
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, CW as u32, CH as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let mut w = e.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(&rgba).map_err(|e| e.to_string())?;
    w.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

/// The cart inside a cart PNG, made by the player or by `encode`.
pub fn decode(png_bytes: &[u8]) -> Result<Cart, String> {
    const NOT: &str = "That image has no Compacted cart in it.";
    let limits = png::Limits {
        bytes: CW * CH * 8 + (1 << 20),
    };
    let mut d = png::Decoder::new_with_limits(std::io::Cursor::new(png_bytes), limits);
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = d.read_info().map_err(|_| NOT)?;
    let mut buf = vec![0; r.output_buffer_size().ok_or(NOT)?];
    let info = r.next_frame(&mut buf).map_err(|_| NOT)?;
    if (info.width as usize, info.height as usize) != (CW, CH) {
        return Err(NOT.into());
    }
    let step = match info.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        _ => return Err(NOT.into()),
    };
    // The low bits of red, green and blue, in order, as the player reads them from RGBA.
    let mut bits = buf
        .chunks_exact(step)
        .take(CW * CH)
        .flat_map(|p| [p[0] & 3, p[1] & 3, p[2] & 3]);
    let mut byte = || -> Option<u8> {
        let mut v = 0u8;
        for _ in 0..4 {
            v = (v << 2) | bits.next()?;
        }
        Some(v)
    };
    let head: Vec<u8> = (0..MAGIC.len() + 4)
        .map(|_| byte())
        .collect::<Option<_>>()
        .ok_or(NOT)?;
    if &head[..MAGIC.len()] != MAGIC {
        return Err(NOT.into());
    }
    let len = u32::from_be_bytes(head[MAGIC.len()..].try_into().expect("4 bytes")) as usize;
    if len > CW * CH * 3 / 4 {
        return Err("That cart is damaged.".into());
    }
    let body: Vec<u8> = (0..len)
        .map(|_| byte())
        .collect::<Option<_>>()
        .ok_or("That cart is damaged.")?;
    let mut json = Vec::new();
    flate2::read::DeflateDecoder::new(&body[..])
        .take(1 << 20)
        .read_to_end(&mut json)
        .map_err(|_| "That cart is damaged.")?;
    serde_json::from_slice(&json).map_err(|_| "That cart is damaged.".into())
}

/// The tags a cart file starts with: `// name: …`, `// author: …`, `// remix-of: NAME by AUTHOR`.
#[derive(Debug, Default, PartialEq)]
pub struct Tags {
    pub name: Option<String>,
    pub author: Option<String>,
    pub remix_of: Vec<Credit>,
}

fn tag(line: &str) -> Option<(&str, &str)> {
    let rest = line.trim_start().strip_prefix("//")?.trim_start();
    let (key, value) = rest.split_once(':')?;
    matches!(key, "name" | "author" | "remix-of").then(|| (key, value.trim()))
}

/// The tags at the top of a cart file, and the code after them.
pub fn tags(code: &str) -> (Tags, &str) {
    let mut t = Tags::default();
    let mut rest = code;
    while let Some((line, after)) = rest
        .split_once('\n')
        .or(Some((rest, "")))
        .filter(|_| !rest.is_empty())
    {
        let Some((key, value)) = tag(line.trim_end_matches('\r')) else {
            break;
        };
        match key {
            "name" => t.name = Some(value.to_owned()),
            "author" => t.author = Some(value.to_owned()),
            _ => {
                let (name, author) = value.rsplit_once(" by ").unwrap_or((value, "unknown"));
                t.remix_of.push(Credit {
                    name: name.trim().to_owned(),
                    author: author.trim().to_owned(),
                });
            }
        }
        rest = after;
    }
    (t, rest)
}

/// Code with these tags at its top, replacing any it had.
pub fn tagged(name: &str, author: &str, remix_of: &[Credit], code: &str) -> String {
    let mut out = format!("// name: {name}\n// author: {author}\n");
    for c in remix_of {
        out.push_str(&format!("// remix-of: {} by {}\n", c.name, c.author));
    }
    out.push_str(tags(code).1);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cart() -> Cart {
        Cart {
            name: "Night Shift".into(),
            author: "@octocat".into(),
            forked_from: vec![Credit {
                name: "Compacted".into(),
                author: "compacted.dev".into(),
            }],
            code: tagged(
                "Night Shift",
                "@octocat",
                &[],
                "function _draw() { cls(1); }\n",
            ),
        }
    }

    #[test]
    fn a_packed_cart_reads_back_whole() {
        let c = cart();
        let png = encode(&c).unwrap();
        assert_eq!(decode(&png).unwrap(), c);
        // The default cart fits, with room to spare.
        let big = Cart {
            code: compacted::player::DEFAULT_CART_JS.into(),
            ..cart()
        };
        assert_eq!(decode(&encode(&big).unwrap()).unwrap(), big);
    }

    #[test]
    fn what_the_site_refuses_is_refused_here() {
        let mut c = cart();
        c.code = "x".repeat(MAX_CODE + 1);
        assert!(encode(&c).is_err());
        let mut c = cart();
        c.name = " ".into();
        assert!(encode(&c).is_err());
        assert!(decode(b"not a png").is_err());
        let mut plain = Vec::new();
        let mut e = png::Encoder::new(&mut plain, CW as u32, CH as u32);
        e.set_color(png::ColorType::Rgba);
        let mut w = e.write_header().unwrap();
        w.write_image_data(&vec![0; CW * CH * 4]).unwrap();
        w.finish().unwrap();
        assert_eq!(
            decode(&plain).unwrap_err(),
            "That image has no Compacted cart in it."
        );
    }

    #[test]
    fn tags_lead_the_file_and_are_replaced_not_stacked() {
        let code = "// name: A\n// author: B\n// remix-of: Compacted by compacted.dev\n// COMPACTED: a comment\ncls();\n";
        let (t, rest) = tags(code);
        assert_eq!(t.name.as_deref(), Some("A"));
        assert_eq!(t.author.as_deref(), Some("B"));
        assert_eq!(
            t.remix_of,
            vec![Credit {
                name: "Compacted".into(),
                author: "compacted.dev".into()
            }]
        );
        assert!(rest.starts_with("// COMPACTED"));
        let again = tagged("C", "D", &[], code);
        assert_eq!(
            again,
            "// name: C\n// author: D\n// COMPACTED: a comment\ncls();\n"
        );
    }
}
