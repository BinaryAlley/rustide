//! Shortening a name in the middle so that it fits (DOCWELL-008, FILEOP-021).

/// The text that stands for the characters left out.
const ELLIPSIS: &str = "...";

/// Returns `text` unchanged when `measure` finds it no wider than `max_width`; otherwise its start, "...", and its end,
/// keeping as many characters as fit and one more at the end than at the start when they cannot be shared evenly.
pub fn shorten_in_middle(text: &str, max_width: f32, measure: impl Fn(&str) -> f32) -> String {
    if measure(text) <= max_width {
        return text.to_owned();
    }
    let characters: Vec<char> = text.chars().collect();
    let shortened = |kept: usize| {
        let head = kept / 2;
        let tail = kept - head;
        let start: String = characters.iter().take(head).collect();
        let end: String = characters.iter().skip(characters.len() - tail).collect();
        format!("{start}{ELLIPSIS}{end}")
    };
    let mut fitting = 0;
    let mut too_many = characters.len();
    while too_many - fitting > 1 {
        let middle = usize::midpoint(fitting, too_many);
        if measure(&shortened(middle)) <= max_width {
            fitting = middle;
        } else {
            too_many = middle;
        }
    }
    shortened(fitting)
}

#[cfg(test)]
#[path = "../tests/unit/middle_ellipsis.rs"]
mod tests;
