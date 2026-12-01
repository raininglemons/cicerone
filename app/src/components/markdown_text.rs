use rune::{Color, El, TextStyle};
use rune_kit::{Kit, Markdown, MarkdownStyle};

/// Agent or ticket text, which carries inline code and emphasis as the Why does.
pub fn markdown_text(src: &str, font: TextStyle, color: Color, k: &Kit) -> El {
    let style = MarkdownStyle::from_kit(k)
        .body_font(font)
        .text(color)
        .strong_color(k.c.text_base)
        .paragraph_margin(0.0, 8.0);
    Markdown::new(src).style(style).build(k)
}
