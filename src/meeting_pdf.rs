//! Plain PDF documents for shared summaries and transcripts: A4, Helvetica (built into every PDF reader, so nothing is
//! embedded), wrapped lines, as many pages as needed.
// shortcut: Helvetica covers Latin text only (WinAnsi); other characters print as "?". Embed a font if meetings need more.
use pdf_writer::{Content, Name, Pdf, Rect, Ref, Str};

pub enum Line { Title(String), Note(String), Heading(String), Text(String) }

const W: f32 = 595.0;
const H: f32 = 842.0;
const MARGIN: f32 = 56.0;

/// Helvetica's advance widths for ASCII 32..126, per 1000 units of font size.
const WIDTHS: [u16; 95] = [278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556,
    1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556,
    333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584];
fn width(text: &str, size: f32, bold: bool) -> f32 {
    let units: u32 = text.chars().map(|c| if (' '..='~').contains(&c) { WIDTHS[c as usize - 32] as u32 } else { 600 }).sum();
    units as f32 / 1000.0 * size * if bold { 1.08 } else { 1.0 }
}
/// A character in the PDF's WinAnsi encoding.
fn ansi(c: char) -> u8 {
    match c {
        ' '..='~' => c as u8,
        '\u{a0}'..='\u{ff}' => c as u32 as u8,
        '€' => 0x80, '‚' => 0x82, '„' => 0x84, '…' => 0x85, '•' => 0x95, '–' => 0x96, '—' => 0x97,
        '‘' => 0x91, '’' => 0x92, '“' => 0x93, '”' => 0x94, '™' => 0x99,
        _ => b'?',
    }
}
/// Splits text into lines no wider than `max` (pure; tested).
pub fn wrap(text: &str, size: f32, bold: bool, max: f32) -> Vec<String> {
    let mut lines = vec![];
    let mut line = String::new();
    for word in text.split_whitespace() {
        let tried = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if width(&tried, size, bold) <= max { line = tried; continue; }
        if !line.is_empty() { lines.push(std::mem::take(&mut line)); }
        // A word longer than a line is cut.
        let mut rest = String::new();
        for c in word.chars() {
            rest.push(c);
            if width(&rest, size, bold) > max { let last = rest.pop().unwrap(); lines.push(std::mem::take(&mut rest)); rest.push(last); }
        }
        line = rest;
    }
    if !line.is_empty() || lines.is_empty() { lines.push(line); }
    lines
}

pub fn document(lines: &[Line]) -> Vec<u8> {
    let mut pages: Vec<Content> = vec![];
    let mut page = Content::new();
    let mut y = H - MARGIN;
    let max = W - 2.0 * MARGIN;
    for line in lines {
        // (font, size, gray, leading, space before, hanging indent for bullets)
        let (bold, size, gray, lead, before, text) = match line {
            Line::Title(t) => (true, 18.0, 0.0, 24.0, 0.0, t),
            Line::Note(t) => (false, 9.0, 0.45, 13.0, 4.0, t),
            Line::Heading(t) => (true, 12.5, 0.0, 18.0, 14.0, t),
            Line::Text(t) => (false, 10.5, 0.1, 15.0, 3.0, t),
        };
        let bullet = text.strip_prefix("• ");
        let indent = if bullet.is_some() { 12.0 } else { 0.0 };
        let rows = wrap(bullet.unwrap_or(text), size, bold, max - indent);
        y -= before;
        for (i, row) in rows.iter().enumerate() {
            if y - lead < MARGIN { pages.push(std::mem::replace(&mut page, Content::new())); y = H - MARGIN; }
            y -= lead;
            page.begin_text();
            page.set_font(Name(if bold { b"F2" } else { b"F1" }), size);
            page.set_fill_gray(gray);
            if i == 0 && bullet.is_some() { page.next_line(MARGIN, y); page.show(Str(&[ansi('•')])); page.end_text(); page.begin_text(); }
            page.next_line(MARGIN + indent, y);
            page.show(Str(&row.chars().map(ansi).collect::<Vec<u8>>()));
            page.end_text();
        }
    }
    pages.push(page);

    let mut pdf = Pdf::new();
    let (catalog, tree, regular, bold) = (Ref::new(1), Ref::new(2), Ref::new(3), Ref::new(4));
    pdf.catalog(catalog).pages(tree);
    let ids: Vec<(Ref, Ref)> = (0..pages.len() as i32).map(|i| (Ref::new(5 + 2 * i), Ref::new(6 + 2 * i))).collect();
    pdf.pages(tree).kids(ids.iter().map(|p| p.0)).count(pages.len() as i32);
    pdf.type1_font(regular).base_font(Name(b"Helvetica")).encoding_predefined(Name(b"WinAnsiEncoding"));
    pdf.type1_font(bold).base_font(Name(b"Helvetica-Bold")).encoding_predefined(Name(b"WinAnsiEncoding"));
    for ((page_id, content_id), content) in ids.into_iter().zip(pages) {
        let mut p = pdf.page(page_id);
        p.parent(tree).media_box(Rect::new(0.0, 0.0, W, H)).contents(content_id);
        p.resources().fonts().pair(Name(b"F1"), regular).pair(Name(b"F2"), bold);
        drop(p);
        pdf.stream(content_id, &content.finish());
    }
    pdf.finish()
}
/// A summary as made by `summary_text` in Markdown, as PDF lines (pure; tested).
pub fn markdown_lines(md: &str) -> Vec<Line> {
    md.lines().filter(|l| !l.trim().is_empty()).map(|l| {
        if let Some(t) = l.strip_prefix("# ") { Line::Title(t.into()) }
        else if let Some(t) = l.strip_prefix("## ") { Line::Heading(t.into()) }
        else if l.starts_with('_') && l.ends_with('_') && l.len() > 1 { Line::Note(l.trim_matches('_').into()) }
        else if let Some(t) = l.strip_prefix("- [ ] ").or_else(|| l.strip_prefix("- [x] ")).or_else(|| l.strip_prefix("- ")) { Line::Text(format!("• {t}")) }
        else { Line::Text(l.into()) }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_wrap_inside_the_page_and_pages_follow() {
        let long = "kata ".repeat(400);
        for row in wrap(&long, 10.5, false, 483.0) { assert!(width(&row, 10.5, false) <= 483.0); }
        assert_eq!(wrap("", 10.5, false, 483.0), vec![String::new()]);
        assert!(wrap(&"x".repeat(300), 10.5, false, 100.0).iter().all(|r| width(r, 10.5, false) <= 100.0), "a long word is cut");
        let md = "# Weekly sync\n\n_Summary of the meeting. AI can be wrong._\n\n## Decisions\n\n- Rilis versi dua (00:05)\n- [ ] Kirim laporan (Budi, Jumat)\n";
        let lines = markdown_lines(md);
        assert!(matches!(&lines[0], Line::Title(t) if t == "Weekly sync"));
        assert!(matches!(&lines[1], Line::Note(t) if t.starts_with("Summary")));
        assert!(matches!(&lines[3], Line::Text(t) if t == "• Rilis versi dua (00:05)"));
        assert!(matches!(&lines[4], Line::Text(t) if t == "• Kirim laporan (Budi, Jumat)"));
        let mut many = vec![Line::Title("T".into())];
        many.extend((0..200).map(|i| Line::Text(format!("[00:{i:02}] Person 1: “Halo” – {long}"))));
        let pdf = document(&many);
        assert!(pdf.starts_with(b"%PDF-"));
        let count = pdf.windows(10).filter(|w| w == b"/Type /Pag").count();
        assert!(count > 20, "many pages: {count}");
    }
}
