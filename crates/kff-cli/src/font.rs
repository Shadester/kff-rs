//! The fonts for the C64 screen. In each row of a glyph, bit 0 is the rightmost pixel.
//! The one for 80 columns is 4x8; its letters are three pixels wide, which leaves a
//! blank column between them. `medium` is 5x8 and `wide` 8x8.

pub type Glyph = [u8; 8];

/// One `u32` per character, eight nibbles from the top row down.
const ASCII: [u32; 95] = [
    0x00000000, 0x04440400, 0x0AA00000, 0x0AEAEA00, 0x046C6C40, 0x0A248A00, 0x04A4A600, 0x04400000,
    0x02444200, 0x08444800, 0x00A4A000, 0x0004E400, 0x00000480, 0x000E0000, 0x00000400, 0x02248800,
    // 0-9 : ; < = > ?
    0x0EAAAE00, 0x04C44E00, 0x0E2E8E00, 0x0E262E00, 0x0AAE2200, 0x0E8E2E00, 0x0E8EAE00, 0x0E224400,
    0x0EAEAE00, 0x0EAE2E00, 0x00404000, 0x00404800, 0x02484200, 0x00E0E000, 0x08424800, 0x0C240400,
    // @ A-O
    0x04AE8600, 0x04AEAA00, 0x0CACAC00, 0x06888600, 0x0CAAAC00, 0x0E8C8E00, 0x0E8C8800, 0x068AA600,
    0x0AAEAA00, 0x0E444E00, 0x0222A400, 0x0AACAA00, 0x08888E00, 0x0AEEAA00, 0x0CAAAA00, 0x04AAA400,
    // P-Z [ \ ] ^ _
    0x0CAC8800, 0x04AAE600, 0x0CACAA00, 0x06842C00, 0x0E444400, 0x0AAAAE00, 0x0AAAA400, 0x0AAEEA00,
    0x0AA4AA00, 0x0AA44400, 0x0E248E00, 0x06444600, 0x08842200, 0x0C444C00, 0x04A00000, 0x000000E0,
    // ` a-o
    0x08400000, 0x00C6AE00, 0x08CAAC00, 0x00688600, 0x026AA600, 0x004AC600, 0x024E4400, 0x006AA62C,
    0x08CAAA00, 0x040C4E00, 0x020222A4, 0x08ACCA00, 0x0C444E00, 0x00AEEA00, 0x00CAAA00, 0x004AA400,
    // p-z { | } ~
    0x00CAAC88, 0x006AA622, 0x00AC8800, 0x006C2C00, 0x04E44200, 0x00AAA600, 0x00AAA400, 0x00AAEE00,
    0x00A44A00, 0x00AAA62C, 0x00E6CE00, 0x06484600, 0x04444440, 0x0C424C00, 0x0006C000,
];

const EXTRA: &[(&str, u32)] = &[
    ("å", 0x40C6AE00),
    ("ä", 0xA0C6AE00),
    ("ö", 0xA04AA400),
    ("Å", 0x404AEA00),
    ("Ä", 0xA4AEAA00),
    ("Ö", 0xA4AAA400),
    ("é", 0x204AC600),
    ("ü", 0xA0AAA600),
    ("●⏺•⬤", 0x000EEE00),
    ("○◯◦", 0x000EAE00),
    ("◐◑◒◓", 0x000ECE00),
    ("·∙", 0x00004000),
    ("…", 0x00000A00),
    ("⎿└", 0x44447000),
    ("❯›▶⏵", 0x08CEC800),
    ("❮‹◀", 0x026E6200),
    ("✢✣✤✥✦✧✱✲✳✴✵✶✷✸✹✺✻✼✽✾✿❇❈❉❊❋*", 0x00A4E4A0),
    ("✓✔", 0x0022A400),
    ("✗✘✕✖×", 0x00AA4AA0),
    ("→➜", 0x004E4000),
    ("←", 0x004E4000),
    ("↑⬆", 0x04E44400),
    ("↓⬇", 0x0444E400),
    ("■◼▪⏹", 0x00EEEE00),
    ("□◻☐", 0x00EAAE00),
    ("☒☑", 0x00EEAE00),
    ("⏸", 0x00AAAA00),
    ("—―", 0x000F0000),
    ("–−", 0x000E0000),
    ("‘’", 0x04400000),
    ("“”", 0x0AA00000),
    ("⚠", 0x044EEF00),
    ("↯⚡", 0x0248E240),
    ("※", 0x00A4A000),
    ("⧉", 0x06EAC000),
    ("°", 0x04A40000),
    ("±", 0x044E40E0),
    ("≤", 0x024840E0),
    ("≥", 0x084280E0),
    ("€", 0x06CAC600),
    ("£", 0x064E4E00),
];

/// Box drawing as arms from the centre: 1 up, 2 down, 4 left, 8 right.
/// Heavy, double and dashed lines are drawn as light ones.
const BOXES: &[(&str, u8)] = &[
    ("─━═┄┅┈┉╌╍╴╶╸╺╼╾", 4 | 8),
    ("│┃║┆┇┊┋╎╏╵╷╹╻╽╿", 1 | 2),
    ("┌┍┎┏╒╓╔", 2 | 8),
    ("┐┑┒┓╕╖╗", 2 | 4),
    ("└┕┖┗╘╙╚", 1 | 8),
    ("┘┙┚┛╛╜╝", 1 | 4),
    ("├┝┞┟┠┡┢┣╞╟╠", 1 | 2 | 8),
    ("┤┥┦┧┨┩┪┫╡╢╣", 1 | 2 | 4),
    ("┬┭┮┯┰┱┲┳╤╥╦", 2 | 4 | 8),
    ("┴┵┶┷┸┹┺┻╧╨╩", 1 | 4 | 8),
    ("┼┽┾┿╀╁╂╃╄╅╆╇╈╉╊╋╪╫╬", 1 | 2 | 4 | 8),
];

/// The characters after ASCII that the C64 can draw by code. Any others are sent
/// as pixels, so these are only the common ones.
const COMMON: &str = "─│┌┐└┘├┤┬┴┼╭╮╰╯█▀▄▌▐░▒▓●·…⎿❯✓→↑↓■";

/// Up to 128 characters with codes.
pub fn coded() -> impl Iterator<Item = char> {
    (' '..='~').chain(COMMON.chars())
}

fn unpack(bits: u32) -> Glyph {
    std::array::from_fn(|row| (bits >> (28 - 4 * row) & 0xf) as u8)
}

fn arms(a: u8) -> Glyph {
    let across = if a & 4 != 0 { 0xc } else { 0 } | if a & 8 != 0 { 0x7 } else { 0 };
    std::array::from_fn(|row| {
        let vertical = (row <= 3 && a & 1 != 0) || (row >= 3 && a & 2 != 0);
        let mut bits = if vertical { 0x4 } else { 0 };
        if row == 3 {
            bits |= across;
        }
        bits
    })
}

/// Rounded corners are the square ones without the corner pixel.
fn rounded(a: u8) -> Glyph {
    let mut glyph = arms(a);
    glyph[3] &= !0x4;
    glyph
}

fn blocks(c: char) -> Option<Glyph> {
    let fill = |rows: std::ops::Range<usize>, bits: u8| -> Glyph {
        std::array::from_fn(|row| if rows.contains(&row) { bits } else { 0 })
    };
    // Quadrants: 1 upper left, 2 upper right, 4 lower left, 8 lower right.
    let quadrants = |q: u8| -> Glyph {
        std::array::from_fn(|row| {
            let q = if row < 4 { q } else { q >> 2 };
            (if q & 1 != 0 { 0xc } else { 0 }) | (if q & 2 != 0 { 0x3 } else { 0 })
        })
    };
    Some(match c {
        '▀' => fill(0..4, 0xf),
        '▔' => fill(0..1, 0xf),
        // Lower eighths, ▁ to █.
        '▁'..='█' => fill(8 - (c as usize - 0x2580)..8, 0xf),
        '▉' | '▊' => fill(0..8, 0xe),
        '▋' | '▌' => fill(0..8, 0xc),
        '▍' | '▎' | '▏' => fill(0..8, 0x8),
        '▐' => fill(0..8, 0x3),
        '▕' => fill(0..8, 0x1),
        '░' => std::array::from_fn(|row| [0x8, 0x2][row % 2]),
        '▒' => std::array::from_fn(|row| [0xa, 0x5][row % 2]),
        '▓' => std::array::from_fn(|row| [0x7, 0xd][row % 2]),
        '▖' => quadrants(4),
        '▗' => quadrants(8),
        '▘' => quadrants(1),
        '▙' => quadrants(1 | 4 | 8),
        '▚' => quadrants(1 | 8),
        '▛' => quadrants(1 | 2 | 4),
        '▜' => quadrants(1 | 2 | 8),
        '▝' => quadrants(2),
        '▞' => quadrants(2 | 4),
        '▟' => quadrants(2 | 4 | 8),
        _ => return None,
    })
}

/// Braille dots, used by many progress spinners.
fn braille(dots: u8) -> Glyph {
    // Bit order in Unicode: three dots down each column, then the bottom row.
    const DOTS: [(usize, u8); 8] = [
        (0, 0x8),
        (2, 0x8),
        (4, 0x8),
        (0, 0x2),
        (2, 0x2),
        (4, 0x2),
        (6, 0x8),
        (6, 0x2),
    ];
    let mut glyph = [0; 8];
    for (bit, (row, pixel)) in DOTS.into_iter().enumerate() {
        if dots & (1 << bit) != 0 {
            glyph[row] |= pixel;
        }
    }
    glyph
}

/// The glyph for a character. Unknown ones show as a small box.
pub fn glyph(c: char) -> Glyph {
    match c {
        ' '..='~' => unpack(ASCII[c as usize - 0x20]),
        '\u{a0}' => [0; 8],
        '╭' => rounded(2 | 8),
        '╮' => rounded(2 | 4),
        '╰' => rounded(1 | 8),
        '╯' => rounded(1 | 4),
        '\u{2800}'..='\u{28ff}' => braille(c as u32 as u8),
        _ => {
            if let Some((_, bits)) = EXTRA.iter().find(|(chars, _)| chars.contains(c)) {
                unpack(*bits)
            } else if let Some((_, a)) = BOXES.iter().find(|(chars, _)| chars.contains(c)) {
                arms(*a)
            } else {
                blocks(c).unwrap_or(unpack(0x0EAAAAE0))
            }
        }
    }
}

/// The 5x8 font of X11, for 64 columns: "Public domain font. Share and enjoy."
/// Eight rows of five bits from the top down, for ASCII and for U+00A0 to U+00FF.
const MEDIUM_ASCII: [u64; 95] = [
    0x0000000000,
    0x0108420080,
    0x0294a00000,
    0x52beafa940,
    0x23a8e2b880,
    0x0214450800,
    0x45288a5140,
    0x0108400000,
    0x0110842080,
    0x0208421100,
    0x0024cf3240,
    0x00084f9080,
    0x0000001888,
    0x00000f0000,
    0x00000011c4,
    0x0084444200,
    0x0114a52880,
    0x01184211c0,
    0x03242643c0,
    0x0788c14980,
    0x01194f1080,
    0x07a1c14980,
    0x0321c94980,
    0x0784422100,
    0x0324c94980,
    0x0325270980,
    0x0018c03180,
    0x000c601888,
    0x0088841040,
    0x0001e07800,
    0x0208211100,
    0x0114220080,
    0x32675ac906,
    0x03252f4a40,
    0x0725c94b80,
    0x0325084980,
    0x0725294b80,
    0x07a1c843c0,
    0x07a1c84200,
    0x03250b4980,
    0x04a5e94a40,
    0x03884211c0,
    0x0388425100,
    0x04a98a5240,
    0x04210843c0,
    0x04bde94a40,
    0x04b5eb5a40,
    0x0325294980,
    0x07252e4200,
    0x03252d5982,
    0x07252e4a40,
    0x0324824980,
    0x0388421080,
    0x04a5294980,
    0x04a5293180,
    0x04a52f7a40,
    0x04a4c64a40,
    0x0462a21080,
    0x07844443c0,
    0x03908421c0,
    0x0420820840,
    0x03842109c0,
    0x0114000000,
    0x000000001e,
    0x0208000000,
    0x0000e949c0,
    0x0421c94b80,
    0x00006420c0,
    0x0084e949c0,
    0x0000cb6180,
    0x01148e2100,
    0x0000c9384c,
    0x0421c94a40,
    0x0100c211c0,
    0x0080210944,
    0x04212e4a40,
    0x03084211c0,
    0x0001aad6a0,
    0x0001c94a40,
    0x0000c94980,
    0x0001c97210,
    0x0000e93842,
    0x00014d4200,
    0x0000660980,
    0x0211c42880,
    0x00012949c0,
    0x0000a52880,
    0x00011ad540,
    0x0001263240,
    0x0001293a4c,
    0x0001e223c0,
    0x32098220c0,
    0x0108421080,
    0xc110641300,
    0x02a8000000,
];
const MEDIUM_LATIN: [u64; 96] = [
    0x0000000000,
    0x0100421080,
    0x0008ea51c4,
    0x0115c42a80,
    0x0022e53a20,
    0x0455f27c80,
    0x2108021080,
    0x7439270b80,
    0x0280000000,
    0x03ab9cd5c0,
    0x328c070000,
    0x0000aa2800,
    0x0000070840,
    0x0000070000,
    0x03bbbeedc0,
    0x0380000000,
    0x0114400000,
    0x0008e201c0,
    0x2284470000,
    0x6098260000,
    0x0110000000,
    0x0001294b90,
    0x03fbd694a0,
    0x0000020000,
    0x0000000088,
    0x2308470000,
    0x2288070000,
    0x0001455000,
    0x8421467880,
    0x8429a111c0,
    0x8220ca7880,
    0x0100442880,
    0x41192f4a40,
    0x22192f4a40,
    0x64992f4a40,
    0x55192f4a40,
    0x90192f4a40,
    0x64992f4a40,
    0x03a94f52c0,
    0x0325084988,
    0x413d0e43c0,
    0x223d0e43c0,
    0x64bd0e43c0,
    0x903d0e43c0,
    0x411c4211c0,
    0x111c4211c0,
    0x229c4211c0,
    0x501c4211c0,
    0x0393d4a5c0,
    0x5525ab4a40,
    0x4119294980,
    0x2219294980,
    0x6499294980,
    0x5519294980,
    0x9019294980,
    0x0000051140,
    0x03ad6d6b80,
    0x4125294980,
    0x2225294980,
    0x64a5294980,
    0x9025294980,
    0x1122a21080,
    0x0439297200,
    0x03254a4a80,
    0x4100e949c0,
    0x2200e949c0,
    0x2280e949c0,
    0x5500e949c0,
    0x0280e949c0,
    0x6498e949c0,
    0x0001e6d9e0,
    0x00006420c4,
    0x4100cb6180,
    0x2200cb6180,
    0x6480cb6180,
    0x0280cb6180,
    0x4100c211c0,
    0x1100c211c0,
    0x2280c211c0,
    0x0280c211c0,
    0xa228274980,
    0x5501c94a40,
    0x4100c94980,
    0x2200c94980,
    0x6480c94980,
    0x5500c94980,
    0x0480c94980,
    0x0008070080,
    0x0000eb6b80,
    0x41012949c0,
    0x22012949c0,
    0x64812949c0,
    0x04812949c0,
    0x2201293a4c,
    0x0421c97210,
    0x0481293a4c,
];

/// The glyph for a character, five pixels wide.
pub fn medium(c: char) -> Glyph {
    let bits = match c {
        ' '..='~' => MEDIUM_ASCII[c as usize - 0x20],
        '\u{a0}'..='\u{ff}' => MEDIUM_LATIN[c as usize - 0xa0],
        // Lines and blocks have to reach the edge.
        _ => return glyph(c).map(|bits| bits << 1 | bits & 1),
    };
    std::array::from_fn(|row| (bits >> (35 - 5 * row) & 0x1f) as u8)
}

/// The lower case character set of the C64, 128 characters by screen code. It comes from
/// the C64 itself, as it is not ours to give away.
pub type Rom = [u8; 1024];

/// Doubles each pixel of the narrow font.
fn stretch(bits: u8) -> u8 {
    (0..4).fold(0, |out, i| out | ((bits >> i & 1) * 3) << (2 * i))
}

/// Like `arms`, but as thick as the letters of the C64.
fn wide_arms(a: u8, rounded: bool) -> Glyph {
    let across = if a & 4 != 0 { 0xf8 } else { 0 } | if a & 8 != 0 { 0x1f } else { 0 };
    let mut glyph = std::array::from_fn(|row| {
        let vertical = (row <= 4 && a & 1 != 0) || (row >= 3 && a & 2 != 0);
        let mut bits = if vertical { 0x18 } else { 0 };
        if row == 3 || row == 4 {
            bits |= across;
        }
        bits
    });
    if rounded {
        let row = if a & 2 != 0 { 3 } else { 4 };
        glyph[row] &= if a & 8 != 0 { !0x10 } else { !0x08 };
    }
    glyph
}

/// The glyph for a character, eight pixels wide, in the font of the C64.
pub fn wide(c: char, rom: &Rom) -> Glyph {
    let at = |code: u8| -> Glyph { std::array::from_fn(|y| rom[usize::from(code) * 8 + y]) };
    // Dots go over small letters, and capitals lose a row for them.
    let accent = |letter: char, top: u8| {
        let mut glyph = wide(letter, rom);
        if letter.is_ascii_uppercase() {
            glyph.copy_within(0..5, 1);
        }
        glyph[0] = top;
        glyph
    };
    match c {
        ' ' | '\u{a0}' => [0; 8],
        '!'..='?' | 'A'..='Z' => at(c as u8),
        '@' | '[' | ']' => at(c as u8 - 0x40),
        'a'..='z' => at(c as u8 - 0x60),
        '£' => at(0x1c),
        '✓' | '✔' => at(0x7a),
        '\\' => at(b'/').map(u8::reverse_bits),
        '_' => [0, 0, 0, 0, 0, 0, 0, 0xff],
        '|' => [0x18; 8],
        'å' => accent('a', 0x18),
        'ä' => accent('a', 0x66),
        'ö' => accent('o', 0x66),
        'ü' => accent('u', 0x66),
        'é' => accent('e', 0x0c),
        'Å' => accent('A', 0x18),
        'Ä' => accent('A', 0x66),
        'Ö' => accent('O', 0x66),
        '╭' => wide_arms(2 | 8, true),
        '╮' => wide_arms(2 | 4, true),
        '╰' => wide_arms(1 | 8, true),
        '╯' => wide_arms(1 | 4, true),
        _ => match BOXES.iter().find(|(chars, _)| chars.contains(c)) {
            Some((_, a)) => wide_arms(*a, false),
            None => glyph(c).map(stretch),
        },
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A stand-in for the font of the C64: another pattern for each code.
    pub fn rom() -> Rom {
        std::array::from_fn(|i| match i / 8 {
            0x20 => 0,
            _ if i % 8 == 0 => 1,
            code => code as u8 + 1,
        })
    }

    #[test]
    fn other_widths_are_distinct_too() {
        let rom = rom();
        for glyph in [medium, |c| wide(c, &tests::rom())] {
            let all: std::collections::HashSet<Glyph> = (' '..='~').map(glyph).collect();
            assert_eq!(all.len(), 95);
        }
        assert_eq!(wide('A', &rom)[1..], [66; 7]);
        assert_eq!(wide('a', &rom)[1..], [2; 7]);
        assert_eq!(medium('─')[3], 0x1f);
        assert_eq!(wide('┌', &rom), [0, 0, 0, 0x1f, 0x1f, 0x18, 0x18, 0x18]);
    }

    #[test]
    fn printable_ascii_is_distinct() {
        let all: std::collections::HashSet<Glyph> = (' '..='~').map(glyph).collect();
        assert_eq!(all.len(), 95);
    }

    #[test]
    fn codes_fit() {
        assert!(coded().count() <= 128);
    }

    #[test]
    fn drawn_shapes() {
        assert_eq!(glyph('─'), [0, 0, 0, 0xf, 0, 0, 0, 0]);
        assert_eq!(glyph('┌'), [0, 0, 0, 0x7, 4, 4, 4, 4]);
        assert_eq!(glyph('▄'), [0, 0, 0, 0, 0xf, 0xf, 0xf, 0xf]);
        assert_eq!(glyph('█'), [0xf; 8]);
        assert_eq!(glyph('▐')[0], 0x3);
    }
}
