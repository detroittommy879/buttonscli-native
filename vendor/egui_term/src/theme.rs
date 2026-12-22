use alacritty_terminal::vte::ansi::{self, NamedColor};
use egui::Color32;

#[derive(Debug, Clone)]
pub struct ColorPalette {
    pub foreground: String,
    pub background: String,
    pub black: String,
    pub red: String,
    pub green: String,
    pub yellow: String,
    pub blue: String,
    pub magenta: String,
    pub cyan: String,
    pub white: String,
    pub bright_black: String,
    pub bright_red: String,
    pub bright_green: String,
    pub bright_yellow: String,
    pub bright_blue: String,
    pub bright_magenta: String,
    pub bright_cyan: String,
    pub bright_white: String,
    pub bright_foreground: Option<String>,
    pub dim_foreground: String,
    pub dim_black: String,
    pub dim_red: String,
    pub dim_green: String,
    pub dim_yellow: String,
    pub dim_blue: String,
    pub dim_magenta: String,
    pub dim_cyan: String,
    pub dim_white: String,
}

impl Default for ColorPalette {
    fn default() -> Self {
        Self {
            foreground: String::from("#d8d8d8"),
            background: String::from("#181818"),
            black: String::from("#181818"),
            red: String::from("#ac4242"),
            green: String::from("#90a959"),
            yellow: String::from("#f4bf75"),
            blue: String::from("#6a9fb5"),
            magenta: String::from("#aa759f"),
            cyan: String::from("#75b5aa"),
            white: String::from("#d8d8d8"),
            bright_black: String::from("#6b6b6b"),
            bright_red: String::from("#c55555"),
            bright_green: String::from("#aac474"),
            bright_yellow: String::from("#feca88"),
            bright_blue: String::from("#82b8c8"),
            bright_magenta: String::from("#c28cb8"),
            bright_cyan: String::from("#93d3c3"),
            bright_white: String::from("#f8f8f8"),
            bright_foreground: None,
            dim_foreground: String::from("#828482"),
            dim_black: String::from("#0f0f0f"),
            dim_red: String::from("#712b2b"),
            dim_green: String::from("#5f6f3a"),
            dim_yellow: String::from("#a17e4d"),
            dim_blue: String::from("#456877"),
            dim_magenta: String::from("#704d68"),
            dim_cyan: String::from("#4d7770"),
            dim_white: String::from("#8e8e8e"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct TerminalTheme {
    palette: Box<ColorPalette>,
}

impl Default for TerminalTheme {
    fn default() -> Self {
        Self {
            palette: Box::<ColorPalette>::default(),
        }
    }
}

impl TerminalTheme {
    /// Resolve an ANSI/OSC palette index to the displayed theme color.
    pub fn query_color(&self, index: usize) -> ansi::Rgb {
        let color = if index < 256 {
            ansi::Color::Indexed(index as u8)
        } else {
            let named = match index {
                256 | 258 => NamedColor::Foreground,
                257 => NamedColor::Background,
                259 => NamedColor::DimBlack,
                260 => NamedColor::DimRed,
                261 => NamedColor::DimGreen,
                262 => NamedColor::DimYellow,
                263 => NamedColor::DimBlue,
                264 => NamedColor::DimMagenta,
                265 => NamedColor::DimCyan,
                266 => NamedColor::DimWhite,
                267 => NamedColor::BrightForeground,
                _ => NamedColor::DimForeground,
            };
            ansi::Color::Named(named)
        };
        let color = self.get_color(color);
        ansi::Rgb {
            r: color.r(),
            g: color.g(),
            b: color.b(),
        }
    }

    pub fn new(palette: Box<ColorPalette>) -> Self {
        Self { palette }
    }

    /// The fixed part of the 256-color palette: a 6x6x6 cube, then grays.
    /// The first 16 colors come from the theme.
    fn ansi256_color(index: u8) -> Color32 {
        match index {
            0..=15 => Color32::from_rgb(0, 0, 0),
            16..=231 => {
                let index = index - 16;
                let level =
                    |step: u8| if step == 0 { 0 } else { step * 40 + 55 };
                Color32::from_rgb(
                    level(index / 36),
                    level(index / 6 % 6),
                    level(index % 6),
                )
            },
            232..=255 => Color32::from_gray((index - 232) * 10 + 8),
        }
    }

    pub fn get_color(&self, c: ansi::Color) -> Color32 {
        match c {
            ansi::Color::Spec(rgb) => Color32::from_rgb(rgb.r, rgb.g, rgb.b),
            ansi::Color::Indexed(index) => {
                if index <= 15 {
                    let color = match index {
                        // Normal terminal colors
                        0 => &self.palette.black,
                        1 => &self.palette.red,
                        2 => &self.palette.green,
                        3 => &self.palette.yellow,
                        4 => &self.palette.blue,
                        5 => &self.palette.magenta,
                        6 => &self.palette.cyan,
                        7 => &self.palette.white,
                        // Bright terminal colors
                        8 => &self.palette.bright_black,
                        9 => &self.palette.bright_red,
                        10 => &self.palette.bright_green,
                        11 => &self.palette.bright_yellow,
                        12 => &self.palette.bright_blue,
                        13 => &self.palette.bright_magenta,
                        14 => &self.palette.bright_cyan,
                        15 => &self.palette.bright_white,
                        _ => &self.palette.background,
                    };

                    return hex_to_color(color)
                        .unwrap_or_else(|_| panic!("invalid color {}", color));
                }

                // Other colors
                Self::ansi256_color(index)
            },
            ansi::Color::Named(c) => {
                let color = match c {
                    NamedColor::Foreground => &self.palette.foreground,
                    NamedColor::Background => &self.palette.background,
                    // Normal terminal colors
                    NamedColor::Black => &self.palette.black,
                    NamedColor::Red => &self.palette.red,
                    NamedColor::Green => &self.palette.green,
                    NamedColor::Yellow => &self.palette.yellow,
                    NamedColor::Blue => &self.palette.blue,
                    NamedColor::Magenta => &self.palette.magenta,
                    NamedColor::Cyan => &self.palette.cyan,
                    NamedColor::White => &self.palette.white,
                    // Bright terminal colors
                    NamedColor::BrightBlack => &self.palette.bright_black,
                    NamedColor::BrightRed => &self.palette.bright_red,
                    NamedColor::BrightGreen => &self.palette.bright_green,
                    NamedColor::BrightYellow => &self.palette.bright_yellow,
                    NamedColor::BrightBlue => &self.palette.bright_blue,
                    NamedColor::BrightMagenta => &self.palette.bright_magenta,
                    NamedColor::BrightCyan => &self.palette.bright_cyan,
                    NamedColor::BrightWhite => &self.palette.bright_white,
                    NamedColor::BrightForeground => {
                        match &self.palette.bright_foreground {
                            Some(color) => color,
                            None => &self.palette.foreground,
                        }
                    },
                    // Dim terminal colors
                    NamedColor::DimForeground => &self.palette.dim_foreground,
                    NamedColor::DimBlack => &self.palette.dim_black,
                    NamedColor::DimRed => &self.palette.dim_red,
                    NamedColor::DimGreen => &self.palette.dim_green,
                    NamedColor::DimYellow => &self.palette.dim_yellow,
                    NamedColor::DimBlue => &self.palette.dim_blue,
                    NamedColor::DimMagenta => &self.palette.dim_magenta,
                    NamedColor::DimCyan => &self.palette.dim_cyan,
                    NamedColor::DimWhite => &self.palette.dim_white,
                    _ => &self.palette.background,
                };

                hex_to_color(color)
                    .unwrap_or_else(|_| panic!("invalid color {}", color))
            },
        }
    }

    pub fn get_bold_color(&self, color: ansi::Color) -> Color32 {
        let bright = match color {
            ansi::Color::Indexed(index @ 0..=7) => {
                ansi::Color::Indexed(index + 8)
            },
            ansi::Color::Named(NamedColor::Foreground) => {
                ansi::Color::Named(NamedColor::BrightForeground)
            },
            ansi::Color::Named(NamedColor::Black) => {
                ansi::Color::Named(NamedColor::BrightBlack)
            },
            ansi::Color::Named(NamedColor::Red) => {
                ansi::Color::Named(NamedColor::BrightRed)
            },
            ansi::Color::Named(NamedColor::Green) => {
                ansi::Color::Named(NamedColor::BrightGreen)
            },
            ansi::Color::Named(NamedColor::Yellow) => {
                ansi::Color::Named(NamedColor::BrightYellow)
            },
            ansi::Color::Named(NamedColor::Blue) => {
                ansi::Color::Named(NamedColor::BrightBlue)
            },
            ansi::Color::Named(NamedColor::Magenta) => {
                ansi::Color::Named(NamedColor::BrightMagenta)
            },
            ansi::Color::Named(NamedColor::Cyan) => {
                ansi::Color::Named(NamedColor::BrightCyan)
            },
            ansi::Color::Named(NamedColor::White) => {
                ansi::Color::Named(NamedColor::BrightWhite)
            },
            other => other,
        };
        self.get_color(bright)
    }
}

fn hex_to_color(hex: &str) -> anyhow::Result<Color32> {
    if hex.len() != 7 {
        return Err(anyhow::format_err!("input string is in non valid format"));
    }

    // Resolved for every cell of every frame, so no general number parsing.
    let digits = hex.as_bytes();
    let channel = |at: usize| {
        let digit = |byte: u8| (byte as char).to_digit(16);
        match (digit(digits[at]), digit(digits[at + 1])) {
            (Some(high), Some(low)) => Ok((high * 16 + low) as u8),
            _ => {
                Err(anyhow::format_err!("input string is in non valid format"))
            },
        }
    };
    let (r, g, b) = (channel(1)?, channel(3)?, channel(5)?);

    Ok(Color32::from_rgb(r, g, b))
}
