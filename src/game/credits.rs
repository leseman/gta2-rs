//! The text of the credits roll.
//!
//! The original game does not have the credits of the roll hard-coded: it
//! reads them from the GXT entry `credits` at start-up and parses the colour
//! codes of the text at run time.
//!
//! The entry holds the whole roll of the original game - the names of the
//! team, the credits of the music and the movie - as one long string.  A
//! `*` ends a line and a `#` followed by a letter is the colour of the line
//! that follows it:
//!
//! ```text
//! ******************** #WA* #WROCKSTAR* #WPRODUCTION* #WOF A* #CGTA2*
//! ```
//!
//! The letters are `W` (white), `C` (cyan), `B` (blue) and `G` (green); the
//! engine falls back to red for every other letter.  A line without a
//! colour code is white.
//!
//! A `*` at the start of a line is an empty line: it draws nothing but takes
//! the space of a line of text, like in the original game.
//!
//! The empty lines at the **start** of the roll do not delay it: the engine
//! draws the first line of the roll at the bottom of the screen and never
//! uses the space that is stored above it.  The English entry of the original
//! game begins with twenty empty lines, and the first line of the roll still
//! appears right away.
//!
//! (Reverse engineered from `gta2.exe`: the routine at `0x449d70` parses the
//! entry `credits` of the GXT file.  It reads the characters of a line with
//! the routine at `0x449d30`, which skips the white space between the lines
//! but keeps the spaces inside of them, and it stores the colour of the line
//! as a small number: `W` is 0, `C` is 1, `B` is 2, `G` is 3 and every other
//! letter is 4.  The routine that draws the roll at `0x453590` and the one
//! that scrolls it at `0x453480` both read the space of the line **after**
//! the one they draw, so the space of the first line is never used.)

/// The colour of a line of the credits roll.
///
/// The colours are the ones the GXT file uses; the engine turns them into
/// the palettes of the front end style file it draws the line with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum CreditsColor {
    White,
    Cyan,
    Blue,
    Green,
    Red,
}

/// One line of the credits roll.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct CreditsLine {
    /// The colour of the line.
    pub(super) color: CreditsColor,
    /// The text of the line.
    pub(super) text: String,
    /// The empty space above the line, in points.
    ///
    /// The engine gives every empty line of the roll the space of a line of
    /// text; the space is the sum of the empty lines above the line.  The
    /// first line of the roll is the exception: the engine draws it at the
    /// bottom of the screen and ignores the space above it, so the empty
    /// lines at the start of the roll do not delay it.
    pub(super) space_before: f32,
}

/// The maximum number of lines of the roll.
///
/// The engine refuses a roll with more lines and reports the error "Too many
/// lines in credits (max is 600)"; the roll of the original game has 508
/// lines of text.
pub(super) const CREDITS_MAX_LINES: usize = 600;

/// The maximum number of characters of a line of the roll.
///
/// The engine refuses a longer line and reports the error "Too many
/// characters in credits line (max is 50)".
pub(super) const CREDITS_MAX_CHARS: usize = 50;

/// The space an empty line of the roll takes, in points.
///
/// The engine adds 20 points to the position of the roll for every empty
/// line; the font of the roll is 18 points high, so there is a gap of two
/// points between two lines of text.
pub(super) const CREDITS_EMPTY_LINE_SPACE: f32 = 20.0;

/// Parse the text of the credits roll.
///
/// The result holds the lines of the roll in the order they are drawn, with
/// the colour of every line and the empty space above it.
pub(super) fn parse_credits(text: &str) -> Vec<CreditsLine> {
    let mut lines: Vec<CreditsLine> = Vec::new();
    let mut chars = text.chars().peekable();
    let mut space_before = 0.0f32;
    loop {
        // The engine skips the white space between the lines of the roll.
        while matches!(chars.peek(), Some(ch) if ch.is_whitespace()) {
            chars.next();
        }
        let Some(&first) = chars.peek() else { break };
        let color = if first == '*' {
            // An empty line: the engine only counts the space it takes.
            chars.next();
            space_before += CREDITS_EMPTY_LINE_SPACE;
            continue;
        } else if first == '#' {
            chars.next();
            // The colour of the line is the letter behind the '#'.
            let mut code = None;
            for ch in chars.by_ref() {
                if !ch.is_whitespace() {
                    code = Some(ch);
                    break;
                }
            }
            match code {
                Some('W') => CreditsColor::White,
                Some('C') => CreditsColor::Cyan,
                Some('B') => CreditsColor::Blue,
                Some('G') => CreditsColor::Green,
                // The engine uses red for every letter it does not know.
                _ => CreditsColor::Red,
            }
        } else {
            // A line without a colour code is white.
            CreditsColor::White
        };

        // The text of the line runs until the next '*'.
        let mut line = String::new();
        for ch in chars.by_ref() {
            if ch == '*' {
                break;
            }
            // The engine drops the line breaks and the tabs of the text.
            if ch == '\n' || ch == '\r' || ch == '\t' {
                continue;
            }
            line.push(ch);
        }
        if line.chars().count() > CREDITS_MAX_CHARS {
            line = line.chars().take(CREDITS_MAX_CHARS).collect();
        }
        if lines.len() >= CREDITS_MAX_LINES {
            break;
        }
        // The engine draws the first line of the roll at the bottom of the
        // screen and never uses the space that is stored above it, so the
        // empty lines at the start of the roll do not delay it.
        let gap = if lines.is_empty() { 0.0 } else { space_before };
        lines.push(CreditsLine {
            color,
            text: line,
            space_before: gap,
        });
        space_before = 0.0;
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_without_a_colour_code_is_white() {
        let lines = parse_credits("ROCKSTAR*");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].color, CreditsColor::White);
        assert_eq!(lines[0].text, "ROCKSTAR");
    }

    #[test]
    fn the_colour_code_belongs_to_the_line_behind_it() {
        let lines = parse_credits("#WROCKSTAR* #BNAME* #CGTA2* #GTEAM*");
        let colors: Vec<CreditsColor> = lines.iter().map(|line| line.color).collect();
        assert_eq!(
            colors,
            [
                CreditsColor::White,
                CreditsColor::Blue,
                CreditsColor::Cyan,
                CreditsColor::Green
            ]
        );
        let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(texts, ["ROCKSTAR", "NAME", "GTA2", "TEAM"]);
    }

    /// The engine skips the white space between the lines, but keeps the
    /// spaces inside of them.
    #[test]
    fn the_spaces_inside_of_a_line_are_kept() {
        let lines = parse_credits("#WOF A DMA DESIGN GAME*");
        assert_eq!(lines[0].text, "OF A DMA DESIGN GAME");
    }

    /// The white space between two lines is skipped, so a line never starts
    /// with a space.
    #[test]
    fn the_white_space_between_the_lines_is_skipped() {
        let lines = parse_credits("#WA*   #WROCKSTAR*");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1].text, "ROCKSTAR");
    }

    /// An empty line is a line of the roll: it takes the space of a line of
    /// text, but it draws nothing.
    #[test]
    fn an_empty_line_takes_the_space_of_a_line_of_text() {
        let lines = parse_credits("#WA**#WB*");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1].text, "B");
        assert_eq!(lines[1].space_before, CREDITS_EMPTY_LINE_SPACE);
    }

    /// Every empty line above a line adds to the space of that line.
    #[test]
    fn the_empty_lines_add_up() {
        let lines = parse_credits("#WA****#WB*");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1].space_before, 3.0 * CREDITS_EMPTY_LINE_SPACE);
    }

    /// The empty lines at the start of the roll do not delay it: the engine
    /// draws the first line of the roll at the bottom of the screen and
    /// ignores the space that is stored above it.
    #[test]
    fn the_empty_lines_at_the_start_of_the_roll_do_not_delay_it() {
        let lines = parse_credits("**********#WA* #WB*");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "A");
        assert_eq!(lines[0].space_before, 0.0);
        // The empty lines between the lines of the roll still count.
        assert_eq!(lines[1].space_before, 0.0);
    }

    /// The empty lines between the lines of the roll keep their space.
    #[test]
    fn the_empty_lines_between_the_lines_of_the_roll_count() {
        let lines = parse_credits("#WA****#WB*");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].space_before, 0.0);
        assert_eq!(lines[1].space_before, 3.0 * CREDITS_EMPTY_LINE_SPACE);
    }

    /// The engine does not know every letter and uses red for the ones it
    /// does not know.
    #[test]
    fn an_unknown_colour_code_is_red() {
        let lines = parse_credits("#XNOPE*");
        assert_eq!(lines[0].color, CreditsColor::Red);
        assert_eq!(lines[0].text, "NOPE");
    }

    /// The roll of the original game is longer than the limit of the engine,
    /// so the text is cut off at the last line that fits.
    #[test]
    fn a_roll_with_too_many_lines_is_cut_off() {
        let text = "#WA*".repeat(CREDITS_MAX_LINES + 10);
        let lines = parse_credits(&text);
        assert_eq!(lines.len(), CREDITS_MAX_LINES);
    }

    /// A line that is too long is cut off at the limit of the engine.
    #[test]
    fn a_line_with_too_many_characters_is_cut_off() {
        let text = format!("#W{}*", "A".repeat(CREDITS_MAX_CHARS + 20));
        let lines = parse_credits(&text);
        assert_eq!(lines[0].text.chars().count(), CREDITS_MAX_CHARS);
    }
}
