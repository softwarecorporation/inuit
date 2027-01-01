//! Gives every node of a screen its rectangle.
//!
//! A stack lays its children out along its main axis with a gap between them.
//! Children start at their named size or the size of their content. They share
//! spare room by grow factor and a shortage by shrink factor times size. Across the main
//! axis a child sits at the start, in the middle, at the end, or it stretches
//! to the full width or height.
//!
//! A size the caller fixes is kept. A size the caller only limits is not
//! filled: a stack that is limited is as large as its content, as a text is,
//! unless it asks for all the room. A child that is stretched fills the stack
//! only where the stack's own size is fixed; under a limit the child is as
//! large as its content and wraps there.
//!
//! In a column of a fixed height, a box that scrolls is no taller than the
//! room that is left in it, and scrolls what does not fit. A child of a column
//! that asks for all the room takes the room that is left, as it does in a
//! row.
//!
//! A word is never broken unless it is longer than a whole line. A text in a
//! row whose longest word does not fit in the room that is left for it keeps
//! its words and moves to a new line of the row, whole, as a row that is told
//! to wrap lays its children out.
//!
//! An input that has the focus is told where its caret is, and it is laid out
//! so that the caret stays in view: a text wider than the field is shifted to
//! keep the caret inside it.
//!
//! For each stack the engine runs in three passes. It finds how large each
//! child wants to be along the main axis, it finds each child's size across the
//! axis, and it lays each child out at its final size and position. A size
//! that was measured for a node is remembered for the constraints it was
//! measured with, so a node is measured once for each size it is offered.
//! The text of a node is laid out once for each room it is offered: the stacks
//! above it take those glyphs and lay it out no second time.
//!
//! Every rectangle is in device pixels, measured from the top left of the
//! screen. Nothing here calls a global allocator: all memory comes from the
//! caller's [`Scratch`], and running out of it is reported as [`Full`].

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing, clippy::unwrap_used)]

use inuit_core::math::clamp;
use inuit_core::scratch::{Full, Scratch, ScratchVec};
use inuit_core::tree::{Align, Axis, Edges, Inline, Justify, Kind, Node, Role, Screen, Size, Style};
use inuit_core::edit::boundary;
use inuit_core::math::Rect;
use inuit_text::{Cell, TextLayout, TextMeasurer};

mod grid;
pub mod motion;
mod rtl;

#[cfg(test)]
thread_local! {
    static OFFERS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn siblings_share_cross_offers_but_keep_their_own_limits() {
    let ir = br#"{"version":7,"root":[
        {"kind":"spacer"}, {"kind":"spacer","style":{"maxWidth":37}},
        {"kind":"spacer","style":{"marginLeft":8}},
        {"kind":"spacer","style":{"marginLeft":8,"width":21}}
    ]}"#;
    let mut bytes = [0; 32768];
    let scratch = &mut Scratch::new(&mut bytes);
    let screen = inuit_core::read_view_ir(ir, None, 1., scratch).expect("screen");
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let face = inuit_text::Face::new(font, 0, 400).expect("font");
    OFFERS.set(0);
    let laid = layout(&screen, 100., 80., &mut inuit_text::SingleFace(&face), scratch).expect("layout");
    let widths: Vec<_> = laid.nodes.iter().skip(1).map(|n| n.rect.w).collect();
    assert_eq!(widths, [100., 37., 92., 21.]);
    assert_eq!(OFFERS.get(), 3);
}

/// A size the caller has fixed, or one the content decides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Constraint {
    /// This many device pixels.
    Fixed(f32),
    /// As large as the content makes the node, but no larger than this many
    /// device pixels.
    AtMost(f32),
    /// As large as the content makes the node.
    Content,
}

/// Where the caret of an input is after layout, in device pixels from the top
/// left of the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caret {
    /// Where the caret stands, across the text.
    pub x: f32,
    /// Where the selection starts, across the text. It equals `x` when nothing
    /// is selected.
    pub anchor_x: f32,
    /// The top and the bottom of the caret, of its selection and of the
    /// underline of the text being composed.
    pub top: f32,
    pub bottom: f32,
    /// The text an input method is composing, from where it starts to where it
    /// ends, across the text.
    pub marked: Option<(f32, f32)>,
}

/// One node after layout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutNode<'a> {
    /// Where the node is, in device pixels from the top left of the screen.
    pub rect: Rect,
    /// The part of the screen the node and its children are confined to, from
    /// the nearest box that cuts its content off. `None` means the whole screen.
    pub clip: Option<Rect>,
    /// Main-axis offset applied to the children, in device pixels.
    pub scroll: f32,
    /// Largest allowed offset in device pixels. Zero for non-scrolling nodes.
    pub scroll_max: f32,
    /// The text of a text node and where each of its glyphs goes.
    pub text: Option<TextLayout<'a>>,
    /// SingleFace needs source positions for fields, focused links and composed spans.
    pub plain_cells: &'a [Cell],
    /// The top left of the text's own box, in device pixels from the top left
    /// of the screen.
    pub text_origin: (f32, f32),
    /// The caret of an input that has the focus. `None` for every other node.
    pub caret: Option<Caret>,
}

impl LayoutNode<'_> {
    pub fn cells(&self) -> &[Cell] {
        if !self.plain_cells.is_empty() { return self.plain_cells; }
        self.text.as_ref().map_or(&[], TextLayout::cells)
    }

    /// Highlights follow the ink, even when insertion stops run past zero.
    #[doc(hidden)]
    pub fn selection_origin(&self, node: &Node<'_>) -> (f32, f32) {
        let (x, y) = self.text_origin;
        if node.kind == Kind::Input && !node.multiline
            && let Some(last) = self.plain_cells.last() && last.right < 0.
            // Only visual replay shifts the ink when tracking retreats. A
            // font that rejected a join left the cells in logical order.
            && self.plain_cells.iter().any(|c| c.level != 0)
            && matches!(rtl::field_run(node.text, None), rtl::FieldRun::Mixed | rtl::FieldRun::Attached | rtl::FieldRun::Controls)
            && inuit_text::starts_right(node.text) {
            return (x - last.right, y);
        }
        (x, y)
    }

    /// True when a point of the screen is on this node and not cut off.
    pub fn contains(&self, x: f32, y: f32) -> bool {
        let inside_clip = self.clip.is_none_or(|clip| clip.contains(x, y));
        self.rect.contains(x, y) && inside_clip
    }
}

/// A plain field omits spaces from its glyphs. Resume at the last ink and
/// replay only its advance and the trailing blanks. Tracking separates
/// characters, so the final caret has no gap after the last advance.
fn plain_pen(face: &inuit_text::Face<'_>, node: &Node<'_>, laid: &TextLayout<'_>, at: usize) -> Option<f32> {
    if laid.lines != 1 || node.style.line_clamp != 0 { return None; }
    let prefix = node.text.get(..at)?;
    let ink = prefix.trim_end_matches([' ', '\t']);
    let start = ink.char_indices().next_back().map_or(0, |(i, _)| i);
    let mut x = if ink.is_empty() { 0. } else { laid.pen_before(node.text, start)? };
    let style = &node.style;
    let px = style.font_size;
    let styled = face.varied(style.font_weight, style.axes);
    let face = styled.as_ref().unwrap_or(face);
    let space = face.glyph(' ');
    for (i, ch) in prefix.get(start..)?.char_indices() {
        let glyph = if matches!(ch, ' ' | '\t') { space } else { face.glyph(ch) };
        let end = start + i + ch.len_utf8();
        let advance = if ch == '\t' { face.advance(space) * 4. * px } else { face.advance(glyph) * px };
        let kern = if end < node.text.len() && space != 0 { face.kerning(glyph, space) * px } else { 0. };
        // Attached marks can move away from the pen. Leave them, missing
        // glyphs and controls to the shaper, as well as gaps within a cluster.
        if glyph == 0 || advance + kern == 0. || (ch.is_control() && ch != '\t')
            || (matches!(ch, '\u{300}'..='\u{36f}') && face.is_mark(glyph)) { return None; }
        if style.letter_spacing != 0. && end < at && !inuit_core::edit::is_grapheme_boundary(prefix, end) { return None; }
        x += if end < at { advance + kern } else { advance };
        if end < node.text.len() { x += style.letter_spacing; }
    }
    Some(x.max(0.))
}

// A missing Latin accent can have a .notdef advance, but it still belongs
// to its base. Use the same span for shaping and replaying the field stops.
fn missing_accent(face: &inuit_text::Face<'_>, node: &Node<'_>, cached: &mut Option<bool>) -> Option<Inline<'static>> {
    let text = node.text;
    let style = &node.style;
    let missing = cached.get_or_insert_with(|| inuit_inaug::missing_accent_of(text, node.multiline, |ch| face.glyph(ch) != 0));
    missing.then_some(Inline { end: text.len(), family: style.family, font_weight: style.font_weight,
        font_size: style.font_size, axes: style.axes, letter_spacing: style.letter_spacing,
        color: style.color, link: None, focused: false })
}

// Keep the temporary node out of ordinary guest layouts.
#[inline(never)]
fn measure_accent<'a>(fonts: &mut impl TextMeasurer, node: &Node<'_>, span: &Inline<'_>, room: f32, scratch: &mut Scratch<'a>) -> Result<TextLayout<'a>, Full> {
    fonts.measure_inline(&Node { inline: core::slice::from_ref(span), ..*node }, room, scratch)
}

// Keep a single stop at the base and move any remaining marks with it.
fn replay_chars(text: &str) -> impl Iterator<Item = (usize, char)> + Clone + '_ {
    text.char_indices().filter(|&(_, c)| !matches!(c, '\u{300}'..='\u{36f}'))
}

// Keep source order for colours, but give each directional piece of a link
// its own visual interval. Spaces between unlike runs follow the paragraph.
fn mixed_ink<'a>(face: &inuit_text::Face<'_>, node: &Node<'_>, laid: &mut TextLayout<'a>, room: f32, ascii_ink: Option<usize>, scratch: &mut Scratch<'a>) -> Result<&'a [Cell], Full> {
    let ascii = ascii_ink.is_some();
    // A split needs ink on at least one side. The measured width omits
    // trailing blanks, so those still need ordinary placement.
    let text = node.text.as_bytes();
    let blank = |at| matches!(text.get(at), Some(b' ' | b'\t'));
    if ascii_ink == Some(laid.glyphs.len()) && laid.lines == 1 && node.style.line_clamp == 0
        && !node.text.ends_with([' ', '\t'])
        && node.inline.iter().all(|run| run.letter_spacing >= 0. && (!blank(run.end) || !blank(run.end - 1))) {
        let mut cells = ScratchVec::with_capacity(scratch, node.inline.len())?;
        let (mut start, mut glyph_end, mut left) = (0, 0, 0.);
        for (span, run) in node.inline.iter().enumerate() {
            let end = run.end;
            glyph_end = if end == text.len() { laid.glyphs.len() } else {
                glyph_end + inuit_inaug::ink_count_of(&text[start..end])
            };
            let right = if blank(end) {
                // Pair kerning stops at the span boundary. Tracking belongs
                // to the preceding letter, even when the next span is a tab.
                let last = laid.glyphs[glyph_end - 1];
                last.x + face.inline_advance(Some(run), last.glyph) * run.font_size + run.letter_spacing
            } else { laid.glyphs.get(glyph_end).map_or(laid.width, |g| g.x) };
            cells.push(scratch, Cell { start, end, top: 0., bottom: laid.height, left, right, level: 0, span, glyph_end })?;
            start = end;
            left = right;
        }
        return Ok(cells.into_slice());
    }
    let styled = face.varied(node.style.font_weight, node.style.axes);
    let face = styled.as_ref().unwrap_or(face);
    let rtl = inuit_text::starts_right(node.text);
    let px = node.style.font_size;
    let mut row_end = 0.;
    let space = face.glyph(' ');
    let f = face.glyph('f');
    let joined = |at: usize, ch: char, glyph: u16| {
        (ch == 'f' && glyph != f) || (ch == 't' && text[at..].starts_with(b"tt") && glyph != face.glyph('t'))
    };
    let height = laid.height / laid.lines.max(1) as f32;
    let ascent = face.ascent() * px + (height - face.line_height() * px) * 0.5;
    let mut top = 0.;
    // The caller excludes authored ellipses and ambiguous fallback dots.
    let mut suffix = 0;
    if node.style.line_clamp != 0 {
        let mark = face.glyph('…');
        let (id, count) = if mark == 0 { (face.glyph('.'), 3) } else { (mark, 1) };
        if laid.glyphs.len() >= count && laid.glyphs.iter().rev().take(count).all(|g| g.glyph == id) {
            suffix = count;
        }
    }
    // Arena growth retains every previous buffer. Count runs before wrapping
    // and allow a split at each line break. Clamped text may hide most runs.
    let breaks = laid.lines.saturating_sub(1) as usize;
    let starts_blank = |at: usize| at > 0 && blank(at) && !blank(at - 1);
    // A single row with ink but no marker fit in full. Tab edges can still
    // split during replay, so keep the span estimate for clamped tabs.
    let fits = breaks == 0 && suffix == 0 && !laid.glyphs.is_empty();
    // Without blanks, each ordinary cluster has ink to carry its advance.
    // Leave LTR marker clipping on the logical replay path.
    let dense = !ascii && (rtl || (suffix == 0 && text.contains(&0xd7)))
        && !text.iter().any(|&b| matches!(b, b' ' | b'\t'));
    let marked = (rtl || dense) && (text.iter().any(|&b| matches!(b, 0xcc | 0xcd))
        || node.text.chars().any(|ch| face.expanded_accent(ch).is_some()));
    let capacity = if !ascii && breaks == 0 && suffix != 0 && laid.glyphs.len() == suffix {
        1
    } else if marked {
        replay_chars(node.text).count().min(laid.glyphs.len() + text.iter().filter(|&&b| matches!(b, b' ' | b'\t')).count())
    } else if !ascii && (node.style.line_clamp == 0 || (fits && !text.contains(&b'\t'))) {
        let mut levels = rtl::Levels::new(node.text, rtl);
        let mut span = 0;
        let mut previous = None;
        let mut steps = 0;
        let runs = node.text.char_indices().filter(|&(at, _)| {
            steps += 1;
            while node.inline.get(span).is_some_and(|s| s.end <= at) { span += 1; }
            let run = (span, levels.at(at));
            previous.replace(run) != Some(run) || (starts_blank(at) && at + 1 < text.len() && {
                let style = &node.inline[span];
                let scale = if text[at] == b'\t' { 4. } else { 1. };
                style.letter_spacing < 0. && face.inline_advance(Some(style), space) * (scale * style.font_size) + style.letter_spacing < 0.
            })
        }).count();
        (runs + breaks).min(steps)
    } else {
        node.inline.len() + breaks + usize::from(suffix != 0)
    };
    let mut cells = ScratchVec::<Cell>::with_capacity(scratch, capacity)?;
    // ASCII without a clamp marker already has its final visual pens.
    let glyphs = laid.glyphs;
    let mut replay = if ascii && suffix == 0 { None } else { Some(scratch.put_slice_mut(glyphs)?) };
    let visible = glyphs.len() - suffix;
    // If even the marker did not fit, distinguish hidden ink from ordinary
    // trailing spaces on a line which reached the limit without truncation.
    let last_ink = if laid.lines == node.style.line_clamp { node.text.trim_end_matches([' ', '\t']).len() } else { 0 };
    let blank_clamp = ascii_ink == Some(0) && glyphs.is_empty() && laid.lines == node.style.line_clamp;
    let mut chars = replay_chars(node.text).peekable();
    let mut attached = false;
    let (mut span, mut index, mut left) = (0, 0, 0.);
    let mut triple = inuit_text::triple_at(face, node.text);
    let mut levels = rtl::Levels::new(node.text, rtl);
    let mut baseline = None;
    let mut script_limit = 0..text.len();
    let mut after_separator = false;
    let mut previous_left = 0.;
    // Dropping the final gap makes the last blank a positive step even
    // when every preceding blank on its row went backwards.
    let finish_row = |last: &mut Cell, blanks: bool, pen: f32, end: f32| {
        if marked { return; }
        if blanks && !ascii { last.left = last.left.min(pen); }
        last.right = end;
    };
    while let Some((start, ch)) = chars.next() {
        while node.inline.get(span).is_some_and(|s| s.end <= start) { span += 1; }
        let run = &node.inline[span];
        // A wrap places its first character in the same iteration. Only
        // the first source character starts without a preceding cell;
        // negative tracking can take a nonempty row back past zero.
        let next_baseline = glyphs.get(index).map(|g| g.baseline);
        let below = laid.lines > 1 && next_baseline.is_some_and(|y| match baseline {
            Some(current) => y != current,
            None => start != 0 && y > top + ascent + height * 0.5,
        });
        let blank = matches!(ch, ' ' | '\t');
        let px = run.font_size;
        let scale = if ch == '\t' { 4. * px } else { px };
        let overflow = blank && (laid.lines > 1 || blank_clamp) && start != 0
            && left + face.inline_advance(Some(run), space) * scale > room + 0.01;
        // With no room for a marker, an overflowing final row of blanks
        // has no visible prefix. Keep only the earlier rows of the link.
        if blank_clamp && overflow && top + height * 1.5 > laid.height {
            let keep = cells.as_slice().partition_point(|cell| cell.top < top);
            inline_rows(face, node, laid, &mut cells.as_mut_slice()[..keep]);
            return Ok(&cells.into_slice()[..keep]);
        }
        // Match break_lines: the first overflowing separator after ink ends
        // its row. Any further blanks start on the next row, like the glyphs.
        let separator = overflow && !after_separator && baseline.is_some() && chars.peek().is_some();
        let wrap = after_separator || if blank { overflow && !separator } else { below };
        after_separator = separator;
        // Linked blanks can fill rows before the marker. Test their destination
        // before moving the pen so the marker row stays outside the link.
        let row_top = if wrap { top + height } else { top };
        if index == visible && (suffix != 0 || start < last_ink)
            && (!blank || row_top + height * 1.5 > laid.height) { break; }
        if wrap {
            if let Some(last) = cells.as_mut_slice().last_mut() { finish_row(last, baseline.is_none(), previous_left, row_end); }
            top = row_top;
            baseline = None;
            left = 0.;
        }
        // Snapshot glyphs already have visual positions. Rebuild the logical
        // pen from IDs so changing focus never mirrors the same run twice.
        let first = index;
        let mut missing = 0;
        let id = if blank {
            space
        } else {
            let Some(glyph) = glyphs.get(index) else { break };
            baseline = Some(glyph.baseline);
            if let Some(ink) = &mut replay { ink[index].x = left; }
            index += 1;
            if joined(start, ch, glyph.glyph) {
                chars.next();
                if triple(start, glyph.glyph) { chars.next(); }
            } else if !ascii && (ch.is_ascii_alphabetic() || face.expanded_accent(ch).is_some()) && let Some(ink) = &mut replay {
                let end = chars.peek().map_or(node.text.len(), |&(at, _)| at);
                if end > start + 1 {
                    // Cached ink is already visual. Restore each attachment
                    // relative to the base, never relative to the row origin.
                    let count = inuit_text::attached_marks(face, &node.text[start..end]);
                    let stop = (index + count).min(visible);
                    attached |= stop > index;
                    for mark in &mut ink[index..stop] {
                        missing += usize::from(mark.glyph == 0);
                        mark.x = left + (mark.x - glyph.x);
                    }
                    index = stop;
                }
            }
            glyph.glyph
        };
        let end = chars.peek().map_or(node.text.len(), |&(at, _)| at);
        let (mut level, mut hebrew) = if ascii { (0, false) } else { levels.inline_at(start, run.end) };
        // The host reshapes lines with an RTL edge or a split kerned pair.
        // Leading digits then inherit only from their own row and span.
        if dense && !marked && breaks != 0 && (start == 0 || wrap) {
            let split_pair = wrap && !hebrew && index >= 2 && cells.as_slice().last().is_some_and(|c| c.span == span && c.level == level)
                && face.inline_kerning(Some(run), glyphs[index - 2].glyph, id) != 0.;
            script_limit = if split_pair || level == 1 || (wrap && ch.is_ascii_digit()) {
                // Count the same source characters as replay, including ligatures.
                let mut tail = chars.clone();
                let mut last = start;
                for g in glyphs[index..visible].iter().take_while(|g| Some(g.baseline) == baseline) {
                    let Some((at, ch)) = tail.next() else { break };
                    last = at;
                    if joined(at, ch, g.glyph) {
                        tail.next();
                        if triple(at, g.glyph) { tail.next(); }
                    }
                }
                if split_pair || level == 1 || text[last] == 0xd7 {
                    let stop = tail.next().map_or(text.len(), |(at, _)| at);
                    if wrap && ch.is_ascii_digit() {
                        levels.restart_script();
                        hebrew = levels.inline_at(start, run.end.min(stop)).1;
                    }
                    start..stop
                } else { 0..text.len() }
            } else { 0..text.len() };
        }
        let mut advance = face.inline_advance(Some(run), id) * scale;
        let nominal = advance;
        if missing != 0 {
            // .notdef participates in the grapheme width and interrupts kerning.
            let step = face.inline_advance(Some(run), 0) * px;
            for _ in 0..missing { advance += step; }
        } else if id != 0 && (suffix == 0 || index < visible) && end < run.end
            && ch != '\t' && !matches!(chars.peek(), Some((_, '\t'))) {
            let next = if matches!(chars.peek(), Some((_, ' '))) { space } else {
                glyphs.get(index).filter(|g| baseline == Some(g.baseline)).map_or(0, |g| g.glyph)
            };
            if next != 0 {
                let kern = if index > first + 1 { face.inline_cluster_kerning(Some(run), &glyphs[first..index], next) }
                    else { face.inline_kerning(Some(run), id, next) };
                if kern != 0. && (ascii || levels.clone().inline_at(end, run.end) == (level, hebrew))
                    && (levels.hebrew_source().is_none_or(|at| !script_limit.contains(&at)) || face.hebrew_kerning()) {
                    advance += kern * px;
                }
            }
        }
        let gap = if end < node.text.len() || suffix != 0 { run.letter_spacing } else { 0. };
        if dense && !marked && let Some(ink) = &mut replay { ink[index - 1].x = advance; }
        row_end = left + advance;
        let right = if blank { left + (advance + gap) } else { row_end + gap };
        if blank && below && !wrap { level = u8::from(rtl); }
        // Blank steps have no glyph to recover their edges if the pen retreats.
        let split = !ascii && right < left && (starts_blank(start) || text.get(start.wrapping_sub(1)) == Some(&b'\t'));
        // Unlike earlier blanks, the final space never pays a tracking gap.
        let keep_edge = ascii || ch == '\t' || (blank && end == text.len());
        if marked {
            cells.push(scratch, Cell { start, end, top, bottom: top + height,
                left: if missing == 0 { advance } else { nominal }, right: 0., level, span, glyph_end: index })?;
        } else if let Some(last) = cells.as_mut_slice().last_mut() && last.span == span && last.level == level
            && last.top == top && !split && (!keep_edge || left >= last.left) {
            last.end = end;
            // Only ASCII can widen the hit interval here. Bidi placement
            // below still needs the logical pen to mirror the run.
            if ascii {
                row_end = row_end.max(last.right);
                last.right = last.right.max(right);
            } else {
                last.right = right;
            }
            last.glyph_end = index;
        } else {
            cells.push(scratch, Cell { start, end, top, bottom: top + height, left, right, level, span, glyph_end: index })?;
        }
        if !ascii { row_end = right - gap; }
        previous_left = left;
        left = right;
    }
    let empty_last = node.style.line_clamp != 0 && laid.height - height > top + height * 0.5;
    if empty_last {
        if let Some(last) = cells.as_mut_slice().last_mut() { finish_row(last, baseline.is_none(), previous_left, row_end); }
        top = laid.height - height;
        left = 0.;
    }
    let Some(glyphs) = replay else {
        inline_rows(face, node, laid, cells.as_mut_slice());
        return Ok(cells.into_slice());
    };
    if suffix != 0 {
        // Rebuild the marker's logical pen too: retained ink may already be
        // mirrored. A zero-length interval keeps it outside every link.
        if ascii { inuit_text::stop_links_at_marker(cells.as_mut_slice(), top, left); }
        let mark = glyphs[visible].glyph;
        let advance = face.advance(mark) * px;
        let step = if suffix == 1 { advance } else { advance + face.kerning(mark, mark) * px + node.style.letter_spacing };
        if marked || dense { left = 0.; }
        for (i, g) in glyphs[visible..].iter_mut().enumerate() { g.x = left + i as f32 * step; }
        let end = node.text.len();
        cells.push(scratch, Cell { start: end, end, top, bottom: laid.height, left,
            right: left + (suffix - 1) as f32 * step + advance, level: u8::from(rtl), span: node.inline.len(), glyph_end: glyphs.len() })?;
    }
    if marked || dense {
        rtl::visual_rows(face, node, laid, cells.as_mut_slice(), glyphs, rtl, marked);
        laid.glyphs = glyphs;
        inline_rows(face, node, laid, cells.as_mut_slice());
        return Ok(cells.into_slice());
    }
    let mut ink = glyphs.iter_mut().enumerate().peekable();
    // Mirror each RTL interval as a unit, then keep its level-2 numbers
    // and Latin runs in reading order, even across a link boundary.
    for group in cells.as_mut_slice().chunk_by_mut(|a, b| a.top == b.top && (a.level == 0) == (b.level == 0)) {
        if empty_last && group[0].start == node.text.len() { break; }
        let (start, end) = (group[0].left, group[group.len() - 1].right);
        let edge = if rtl { laid.width } else { start + end };
        // Keep a shared link edge exact: (start + end) - end can round
        // past the preceding cluster, leaving a gap at its final pen.
        let mirror = |x| if !rtl && x == end { start } else if !rtl && x == start { end } else { edge - x };
        for run in group.chunk_by_mut(|a, b| a.level == b.level) {
            let reverse = run[0].level == 1;
            let shift = if run[0].level == 2 { edge - run[run.len() - 1].right - run[0].left } else { 0. };
            for cell in run {
                let style = node.inline.get(cell.span);
                let px = style.map_or(px, |s| s.font_size);
                // Only now are the run endpoints no longer needed for placement.
                // A backwards step cannot erase an earlier part of the link.
                let tight = !ascii && style.is_some_and(|s| s.letter_spacing < 0.);
                let (mut low, mut high) = (cell.left, cell.right);
                while let Some((_, glyph)) = ink.next_if(|(i, _)| *i < cell.glyph_end) {
                    // An attachment's ink is not the next pen edge.
                    if attached && tight && !reverse {
                        while let Some((_, mark)) = ink.next_if(|(i, g)| *i < cell.glyph_end
                            && (face.inline_advance(style, g.glyph) == 0. || face.is_mark(g.glyph))) {
                            mark.x += shift;
                        }
                    }
                    if tight {
                        let next = if let Some((_, g)) = ink.peek().filter(|(i, _)| *i < cell.glyph_end) {
                            g.x
                        } else if blank(cell.end - 1) {
                            // Trailing spaces have no glyph to record the pen after the ink.
                            glyph.x + face.inline_advance(style, glyph.glyph) * px + node.inline[cell.span].letter_spacing
                        } else { cell.right };
                        if next > glyph.x {
                            low = low.min(glyph.x);
                            high = high.max(next);
                        }
                    }
                    glyph.x = if reverse { edge - (glyph.x + face.inline_advance(style, glyph.glyph) * px) } else { glyph.x + shift };
                }
                (cell.left, cell.right) = if reverse { (mirror(high), mirror(low)) }
                    else { (low + shift, high + shift) };
            }
        }
    }
    // Clip in visual coordinates. In RTL the marker comes first in hit
    // order, but overlapping ink still contributes to the focus underline.
    if !ascii && suffix != 0 && !rtl
        && let Some((_, before)) = cells.as_mut_slice().split_last_mut() {
        inuit_text::stop_links_at_marker(before, top, left);
    }
    laid.glyphs = glyphs;
    inline_rows(face, node, laid, cells.as_mut_slice());
    Ok(cells.into_slice())
}

// A focus change replays cached glyphs. Recover the height of each row
// from its own spans rather than dividing the label into equal strips.
fn inline_rows(face: &inuit_text::Face<'_>, node: &Node<'_>, laid: &TextLayout<'_>, cells: &mut [Cell]) {
    if laid.lines > 1 {
        inuit_text::inline_rows(face, &node.style, node.inline, cells);
    }
}

// Colours and link underlines need one interval per visible span per line.
// Follow the placed glyphs so a split pair stays split and a clamp stops
// before the hidden text. The ellipsis belongs to the parent style.
fn inline_ink<'a>(face: &inuit_text::Face<'_>, node: &Node<'_>, laid: &TextLayout<'_>, scratch: &mut Scratch<'a>) -> Result<&'a [Cell], Full> {
    let mut cells = ScratchVec::<Cell>::with_capacity(scratch, node.inline.len().min(laid.glyphs.len()))?;
    let height = laid.height / laid.lines.max(1) as f32;
    let px = node.style.font_size;
    let ascent = face.ascent() * px + (height - face.line_height() * px) * 0.5;
    let mut chars = node.text.char_indices().filter(|&(_, ch)| inuit_text::plain_ink(ch)).peekable();
    let mut triple = inuit_text::triple_at(face, node.text);
    let mut span = 0;
    for (index, glyph) in laid.glyphs.iter().enumerate() {
        let Some((mut start, ch)) = chars.next() else { break };
        let mut end = start + ch.len_utf8();
        if node.style.line_clamp > 0 && index + 1 == laid.glyphs.len() && glyph.glyph == face.glyph('…') && ch != '…' {
            start = node.text.len();
            end = start;
        } else if let Some(&(at, next)) = chars.peek() && at == end
            && matches!((ch, next), ('f', 'f' | 'i' | 'l') | ('t', 't'))
            && glyph.glyph != face.glyph(ch) {
            chars.next();
            end += next.len_utf8();
            if triple(start, glyph.glyph) {
                chars.next();
                end += 1;
            }
        }
        let top = if laid.lines == 1 { 0. } else { glyph.baseline - ascent };
        while node.inline.get(span).is_some_and(|s| s.end <= start) { span += 1; }
        let px = node.inline.get(span).map_or(px, |s| s.font_size);
        let right = laid.glyphs.get(index + 1).filter(|g| g.baseline == glyph.baseline && chars.peek().is_some_and(|&(at, _)| at == end))
            .map_or_else(|| {
                glyph.x + face.inline_advance(node.inline.get(span), glyph.glyph) * px
            }, |g| g.x);
        if let Some(last) = cells.as_mut_slice().last_mut() && last.span == span && last.top == top {
            last.end = end;
            last.right = right;
            last.glyph_end = index + 1;
        } else {
            cells.push(scratch, Cell { start, end, top, bottom: top + height, left: glyph.x, right,
                level: 0, span, glyph_end: index + 1 })?;
        }
    }
    inline_rows(face, node, laid, cells.as_mut_slice());
    Ok(cells.into_slice())
}

// A trailing Latin letter may wrap independently after a joiner. Replay
// the prefix without its final tracking or any kerning across the break.
#[inline(never)]
fn wrap_joined<'a>(face: &inuit_text::Face<'_>, node: &Node<'_>, mut first: TextLayout<'a>, cells: &[Cell],
    room: f32, laid: &mut TextLayout<'a>, scratch: &mut Scratch<'a>) -> Result<&'a [Cell], Full> {
    let mut chars = node.text.chars();
    let Some(ch) = chars.next_back() else { return Ok(&[]) };
    let Some((last, prefix)) = first.glyphs.split_last() else { return Ok(&[]) };
    let head = chars.as_str();
    if !ch.is_ascii_alphabetic() || !head.ends_with('\u{200d}') || last.glyph != face.glyph(ch)
        || !chars.all(|c| matches!(c, 'א'..='ת' | '\u{200d}') || c.is_ascii_alphabetic()) { return Ok(&[]); }
    // Adjacent stops in one ligature share an ink range and cannot split.
    let Some((_, &tail)) = cells.iter().zip(cells.iter().skip(1)).find(|(a, b)|
        b.start == head.len() && a.end == b.start && a.glyph_end < b.glyph_end) else { return Ok(&[]) };
    let width = tail.right - tail.left;
    if width > room { return Ok(&[]); }
    first.glyphs = prefix;
    let stops = field_ink(face, &Node { text: head, ..*node }, &mut first, scratch)?;
    if first.width > room || first.width < width { return Ok(&[]); }
    let mut ink = ScratchVec::with_capacity(scratch, first.glyphs.len() + 1)?;
    for &glyph in first.glyphs { ink.push(scratch, glyph)?; }
    let left = first.width - width;
    ink.push(scratch, inuit_text::Placed { x: left, baseline: last.baseline + first.height, ..*last })?;
    let mut rows = ScratchVec::with_capacity(scratch, stops.len() + 1)?;
    for &stop in stops { rows.push(scratch, stop)?; }
    rows.push(scratch, Cell { left, right: first.width, top: first.height, bottom: first.height * 2., glyph_end: ink.len(), ..tail })?;
    *laid = TextLayout { glyphs: ink.into_slice(), lines: 2, height: first.height * 2., ..first };
    Ok(rows.into_slice())
}

// A single line already has every ink pen, including kerning and tracking.
// Recover only the blanks missing from the glyph cache and the final advance.
fn field_ink<'a>(face: &inuit_text::Face<'_>, node: &Node<'_>, laid: &mut TextLayout<'a>, scratch: &mut Scratch<'a>) -> Result<&'a [Cell], Full> {
    if face.is_variable() { varied_field(face, node, laid, scratch) }
    else { field_replay(face, node, laid, scratch) }
}

// Keep the temporary Face off the fixed-font guest stack.
#[inline(never)]
fn varied_field<'a>(face: &inuit_text::Face<'_>, node: &Node<'_>, laid: &mut TextLayout<'a>, scratch: &mut Scratch<'a>) -> Result<&'a [Cell], Full> {
    let style = &node.style;
    let styled = face.varied(style.font_weight, style.axes);
    let face = styled.as_ref().unwrap_or(face);
    field_replay(face, node, laid, scratch)
}

#[inline(never)]
fn field_replay<'a>(face: &inuit_text::Face<'_>, node: &Node<'_>, laid: &mut TextLayout<'a>, scratch: &mut Scratch<'a>) -> Result<&'a [Cell], Full> {
    let style = &node.style;
    let px = style.font_size;
    let space = face.glyph(' ');
    let f = face.glyph('f');
    let mixed = !node.text.is_ascii();
    let replay = mixed && node.text.chars().any(rtl::transparent);
    if replay && inuit_text::has_latin_pair(node.text) {
        laid.glyphs = inuit_text::unjoined_ink(face, node.text, laid.glyphs, scratch)?;
    }
    // An admitted final composition outside the plain repertoire still
    // occupies two logical slots. Collapse it before looking ahead for kern.
    let composition = rtl::terminal_composition(face, node.text);
    let composed = |at| composition.filter(|&(start, _)| start == at).map(|(_, id)| id);
    let mut chars = node.text.char_indices().filter(|&(_, c)| !rtl::field_mark(c)).peekable();
    // A letter absorbs its trailing joiners. After a directional control
    // the joiner can instead own a stop, so keep space for it there.
    let count = if mixed {
        let mut base = None;
        chars.clone().filter(|&(_, ch)| {
            if matches!(ch, '\u{200c}' | '\u{200d}') { return base.is_none_or(rtl::invisible); }
            base = Some(ch);
            true
        }).count()
    } else { node.text.len() };
    let mut cells = ScratchVec::with_capacity(scratch, count)?;
    let mut glyphs = laid.glyphs.iter().peekable();
    let mut triple = inuit_text::triple_at(face, node.text);
    let mut ligature = inuit_text::latin_ligatures(face);
    let marked = node.text.strip_suffix("j\u{323}").or_else(|| node.text.strip_suffix("i\u{305}"))
        .filter(|s| s.chars().rev().take_while(|&c| rtl::transparent(c)).count() == 2).map(str::len);
    let mut joined = |at: usize| {
        if !replay { return None; }
        let mut tail = node.text.get(at..)?.char_indices().filter(|&(_, c)| !rtl::transparent(c));
        let (_, first) = tail.next()?;
        let (second_at, second) = tail.next()?;
        if composed(at + second_at).is_some() || (second == 'j' && marked != Some(at + second_at)) { return None; }
        let third = if second == 'f' {
            tail.next().filter(|&(offset, c)| marked == Some(at + offset)
                || (matches!(c, 'i' | 'l') && composed(at + offset).is_none()))
        } else { None };
        let (id, len) = ligature(first, second, third.map(|(_, c)| c))?;
        let last = if len == 3 { third?.0 } else { second_at };
        Some((if marked == Some(at + last) { node.text.len() } else { at + last + 1 }, id))
    };
    let mut left = 0.;
    let rtl = mixed && inuit_text::starts_right(node.text);
    let mut levels = rtl::Levels::new(node.text, rtl);
    // Currency and digits can inherit Hebrew while reading left to right.
    // Attached marks never start a cell. Only pasted ligatures are outside
    // the script classifier's alphabet at the remaining cell boundaries.
    let script = mixed && !node.text.chars().any(|c| matches!(c, '\u{fb00}'..='\u{fb06}'));
    let direction = |levels: &mut rtl::Levels<'_>, at| if script {
        levels.inline_at(at, node.text.len())
    } else { (levels.at(at), false) };
    while let Some((start, ch)) = chars.next() {
        if rtl::invisible(ch) {
            // A directional mark has a stop but no ink. Other default
            // ignorables can leave a placeholder in the plain glyph cache.
            if inuit_text::plain_ink(ch) { glyphs.next(); }
            let at = laid.glyphs.len() - glyphs.len();
            let level = match ch {
                '\u{61c}' | '\u{200f}' => 1,
                '\u{200e}' => 2 * u8::from(rtl),
                _ => cells.as_slice().last().map_or(u8::from(rtl), |c: &Cell| c.level),
            };
            let mut end = start + ch.len_utf8();
            // After a control, ZWJ shares its shaping cluster but keeps a
            // separate grapheme stop. Two leading joiners form one grapheme.
            let leading_joiner = matches!(ch, '\u{200c}' | '\u{200d}');
            let second = chars.next_if(|&(_, c)| c == '\u{200d}' || (leading_joiner && c == '\u{200c}'));
            if let Some((_, c)) = second {
                if inuit_text::plain_ink(c) { glyphs.next(); }
                end += c.len_utf8();
            }
            let gap = if chars.peek().is_some() { style.letter_spacing } else { 0. };
            let cell = Cell { start, end, top: 0., bottom: laid.height, left: 0., right: gap, level, span: at, glyph_end: at };
            if let Some((mid, _)) = second && !leading_joiner {
                cells.push(scratch, Cell { end: mid, ..cell })?;
                cells.push(scratch, Cell { start: mid, ..cell })?;
            } else { cells.push(scratch, cell)?; }
            continue;
        }
        let first = laid.glyphs.len() - glyphs.len();
        let glyph = if matches!(ch, ' ' | '\t') { space } else {
            // A font can substitute f itself for a pair. Only GSUB replay
            // can recover the missing boundary in that case.
            let Some(ink) = glyphs.next() else {
                return inuit_text::plain_cells(face, node.text, style, f32::INFINITY, scratch);
            };
            composed(start).unwrap_or(ink.glyph)
        };
        let pair = (ch == 'f' && glyph != f && chars.next_if(|&(at, c)| at == start + 1 && matches!(c, 'f' | 'i' | 'l')).is_some())
            || (ch == 't' && glyph != face.glyph('t') && chars.next_if(|&(at, c)| at == start + 1 && c == 't').is_some());
        let letters = if pair && triple(start, glyph) { chars.next(); 3 } else if pair { 2 } else { 1 };
        let end = chars.peek().map_or(node.text.len(), |&(at, _)| at);
        if end > start + letters && composed(start).is_none() && (ch.is_ascii_alphabetic() || face.expanded_accent(ch).is_some()) {
            let last = start + letters - 1;
            for _ in 0..inuit_text::attached_marks(face, &node.text[last..end]) { glyphs.next(); }
        }
        let glyph_end = laid.glyphs.len() - glyphs.len();
        // Only the first slot paints. Consume the exact source range chosen
        // by the font, including any transparent placeholders inside it.
        let across = if matches!(ch, 'f' | 't') { joined(start) } else { None };
        let (glyph, mut end) = if let Some((limit, id)) = across {
            while let Some((_, c)) = chars.next_if(|&(at, _)| at < limit) {
                if inuit_text::plain_ink(c) { glyphs.next(); }
            }
            (id, limit)
        } else { (glyph, end) };
        // Joiners belong to the preceding grapheme, unlike a zero-width space.
        while let Some((at, joiner)) = chars.next_if(|&(_, c)| matches!(c, '\u{200c}' | '\u{200d}')) {
            if inuit_text::plain_ink(joiner) { glyphs.next(); }
            end = at + joiner.len_utf8();
        }
        let (level, hebrew) = if mixed { direction(&mut levels, start) } else { (0, false) };
        // Subtracting two rounded logical pens loses bits at a visual
        // midpoint. Keep each mixed cluster's step until visual placement.
        let right = if mixed {
            let mut step = face.advance(glyph) * if ch == '\t' { 4. } else { 1. } * px;
            // With glyph classes a missing mark advances the cluster, but
            // does not create another insertion point.
            if (glyph_end > first + 1 && laid.glyphs[first + 1].glyph == 0)
                || (across.is_some() && end == node.text.len() && marked.is_some()
                    && node.text.ends_with('\u{305}') && face.glyph('\u{305}') == 0) {
                step += face.advance(0) * px;
            }
            if chars.peek().is_some() {
                let mut following = glyphs.clone();
                // Skip the control placeholders in lockstep with the text.
                for (next_at, c) in chars.clone() {
                    if ch == '\t' || glyph == 0 || matches!(c, '\t' | '\u{61c}' | '\u{200f}') { break; }
                    if rtl::invisible(c) {
                        if inuit_text::plain_ink(c) { following.next(); }
                        continue;
                    }
                    let next = if c == ' ' { space }
                        else if let Some(id) = composed(next_at) { id }
                        else if matches!(c, 'f' | 't') && let Some((_, id)) = joined(next_at) { id }
                        else { following.next().map_or(0, |g| g.glyph) };
                    if next == 0 { break; }
                    let kern = if ch == ' ' || across.is_some() { face.kerning(glyph, next) }
                        else { face.cluster_kerning(&laid.glyphs[first..glyph_end], next) };
                    if kern != 0. && direction(&mut levels.clone(), next_at) == (level, hebrew)
                        && (!hebrew || face.hebrew_kerning()) {
                        step += kern * px;
                    }
                    break;
                }
            }
            // Stops add the whole cluster width. Ink adds the advance and
            // tracking separately, in visual order. Keep both until reorder.
            left = step;
            if chars.peek().is_some() { step + style.letter_spacing } else { step }
        } else if chars.peek().is_some_and(|&(_, c)| !matches!(c, ' ' | '\t')) && let Some(next) = glyphs.peek() {
            next.x
        } else {
            let mut advance = face.advance(glyph) * if ch == '\t' { 4. } else { 1. } * px;
            if chars.peek().is_some() && glyph != 0 && space != 0 { advance += face.kerning(glyph, space) * px; }
            left + advance + if chars.peek().is_some() { style.letter_spacing } else { 0. }
        };
        // Single-line plain fields have no inline spans. Until reorder writes
        // visual cells, use that slot for the start of the logical ink range.
        let cell = Cell { start, end, top: 0., bottom: laid.height, left, right,
            level, span: if mixed { first } else { 0 }, glyph_end };
        if across.is_some() {
            let mut from = start;
            for (offset, c) in node.text[start..end].char_indices().skip(1) {
                if rtl::field_mark(c) { continue; }
                if matches!(c, '\u{200c}' | '\u{200d}') && !inuit_core::edit::is_grapheme_boundary(node.text, start + offset) { continue; }
                cells.push(scratch, Cell { start: from, end: start + offset, ..cell })?;
                from = start + offset;
            }
            cells.push(scratch, Cell { start: from, ..cell })?;
        } else if pair {
            let edge = |i| left + (right - left) * i as f32 / letters as f32;
            for i in 0..letters {
                let mut part = Cell { start: start + i, end: if i + 1 == letters { end } else { start + i + 1 }, ..cell };
                if !mixed { (part.left, part.right) = (edge(i), edge(i + 1)); }
                cells.push(scratch, part)?;
            }
        } else {
            cells.push(scratch, cell)?;
        }
        if !mixed { left = right; }
    }
    if mixed { rtl::reorder(node, laid, cells.as_mut_slice(), face, joined, composition, scratch)?; }
    Ok(cells.into_slice())
}

/// Recover the plain measurer's line positions from its placed glyphs. It
/// omits spaces and breaks; probe the advance only where no next pen exists.
fn plain_field<'a>(fonts: &mut impl TextMeasurer, node: &Node<'_>, laid: &TextLayout<'_>, scratch: &mut Scratch<'a>) -> Result<&'a [Cell], Full> {
    let empty_span = node.style.line_clamp != 0 && laid.glyphs.is_empty() && !node.inline.is_empty();
    let marker_only = node.multiline && node.style.line_clamp == 1 && matches!(laid.glyphs.len(), 1 | 3);
    let probe = if empty_span || marker_only {
        // A shaper that supplies cells intentionally left this row empty.
        // Do not assign the ellipsis to the first hidden character.
        let span = node.inline.first().map(|first| inuit_core::tree::Inline { end: 2, ..*first });
        let probe = fonts.measure_inline(&Node { text: " x", inline: span.as_slice(), ..*node }, f32::INFINITY, scratch)?;
        if !probe.cells().is_empty() { return Ok(&[]); }
        probe
    } else {
        fonts.measure_styled(" x", &node.style, f32::INFINITY, scratch)?
    };
    let Some(sample) = probe.glyphs.first() else { return Ok(&[]) };
    let line = probe.height;
    let mut cells = ScratchVec::with_capacity(scratch, node.text.chars().count())?;
    let mut glyphs = laid.glyphs.iter().peekable();
    let (mut x, mut top) = (0., 0.);
    let mut chars = node.text.char_indices().peekable();
    while let Some((start, ch)) = chars.next() {
        let end = start + ch.len_utf8();
        let width = match ch {
            '\n' => 0.,
            ' ' => sample.x,
            '\t' => sample.x * 4.,
            _ => {
                let Some(glyph) = glyphs.next() else { break };
                x = glyph.x;
                top = glyph.baseline - sample.baseline;
                if let Some(next) = glyphs.peek() && next.baseline == glyph.baseline
                    && chars.peek().is_some_and(|(_, c)| !c.is_whitespace()) {
                    next.x - x
                } else {
                    fonts.measure_styled(&node.text[start..end], &node.style, f32::INFINITY, scratch)?.width
                }
            }
        };
        cells.push(scratch, Cell { start, end, top, bottom: top + line, left: x, right: x + width,
            level: 0, span: 0, glyph_end: laid.glyphs.len() - glyphs.len() })?;
        x += width;
        if ch == '\n' { x = 0.; top += line; }
    }
    Ok(cells.into_slice())
}

fn mixed_line(text: &str, cells: &[Cell]) -> bool {
    !text.is_ascii() && cells.first().zip(cells.last()).is_some_and(|(a, b)| {
        a.top == b.top && cells.iter().any(|c| c.level != a.level)
            && rtl::field_run(text, None) != rtl::FieldRun::Unsupported
    })
}

/// At a soft wrap use the leading edge of the next row. A final newline
/// leaves an empty row with no cell to supply that edge.
pub fn field_position(text: &str, cells: &[Cell], line: f32, byte: usize) -> (f32, f32) {
    if mixed_line(text, cells) { return (rtl::pen(cells, byte), 0.); }
    if byte < text.len() && let Some(c) = cells.iter().find(|c| c.start <= byte && byte < c.end) {
        return (if c.level % 2 == 0 { c.left } else { c.right }, c.top);
    }
    field_end(text, cells, line)
}

fn field_end(text: &str, cells: &[Cell], line: f32) -> (f32, f32) {
    // The last visual cell usually ends the text, even across soft wraps.
    let last = cells.last().filter(|c| c.end == text.len()).or_else(|| cells.iter().max_by_key(|c| c.end));
    let Some(last) = last else { return (0., 0.) };
    if text.ends_with('\n') { return (0., last.top + line); }
    (if last.level % 2 == 0 { last.right } else { last.left }, last.top)
}

/// Pick a row first, then the nearest insertion point on that row.
pub fn field_hit(text: &str, cells: &[Cell], line: f32, x: f32, top: f32) -> usize {
    // Absolute distances have a clear sign bit, so their bits sort in the
    // same order as total_cmp. Break a distance tie by logical byte offset.
    let column = |pen: f32, byte| ((pen - x).abs().to_bits(), byte);
    if mixed_line(text, cells) {
        let mut best = column(rtl::end_pen(cells), text.len());
        for (cell, pen) in rtl::stops(cells) {
            best = best.min(column(pen, cell.start));
        }
        return best.1;
    }
    let (end, bottom) = field_end(text, cells, line);
    let attached = |cell: &Cell| matches!(text.as_bytes().get(cell.start), Some(0xcc | 0xcd))
        && !inuit_core::edit::is_grapheme_boundary(text, cell.start);
    // Equal outer rows are a hint to skip narrowing, not an ordering guarantee.
    let cells = if cells.first().zip(cells.last()).is_some_and(|(a, b)| a.top != b.top)
        && let Some(native) = inuit_inaug::viewport() {
        let nearest = native.field_rows(cells, top, bottom);
        // A row containing only attached marks has no insertion point.
        if nearest.first().is_some_and(attached) { cells } else { nearest }
    } else { cells };
    let row = |y: f32| (y - top).abs().to_bits();
    let mut best = (row(bottom), column(end, text.len()));
    for cell in cells {
        // Plain cells preserve each mark's byte offset. Its pen can coincide
        // with the next letter, but it is not a separate insertion point.
        if attached(cell) { continue; }
        let pen = if cell.level % 2 == 0 { cell.left } else { cell.right };
        best = best.min((row(cell.top), column(pen, cell.start)));
    }
    let (_, (_, byte)) = best;
    inuit_core::edit::grapheme_boundary(text, byte)
}

/// What a node does that a person may not expect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WarningKind {
    /// A child is larger than the room inside the node, and the node does not
    /// cut its content off, so the child shows outside the node.
    Overflows,
    /// A text has a line that is wider than its box.
    TextWiderThanBox,
    /// A text has more lines than its box is tall.
    TextTallerThanBox,
}

impl WarningKind {
    /// The warning in words.
    pub const fn text(self) -> &'static str {
        match self {
            Self::Overflows => "a child is larger than the room inside this node",
            Self::TextWiderThanBox => "a line of text is wider than its box",
            Self::TextTallerThanBox => "the text has more lines than its box is tall",
        }
    }
}

/// A warning about one node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Warning {
    /// The position of the node in the screen.
    pub node: u32,
    pub kind: WarningKind,
}

/// A screen after layout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout<'a> {
    /// One entry for each node of the screen, in the same order.
    pub nodes: &'a [LayoutNode<'a>],
    /// Empty when node storage already follows paint order.
    pub paint_indices: &'a [u32],
    pub warnings: &'a [Warning],
    /// The size of the screen, in device pixels.
    pub width: f32,
    pub height: f32,
}

impl Layout<'_> {
    /// Search front to back, stopping at the first accepted node.
    pub fn topmost(&self, mut accepts: impl FnMut(usize) -> bool) -> Option<usize> {
        if self.paint_indices.is_empty() {
            return (0..self.nodes.len()).rfind(|&i| accepts(i));
        }
        self.paint_indices.iter().map(|&i| i as usize).rfind(|&i| accepts(i))
    }

    /// The topmost rectangular hit, without the screen's corner radii.
    pub fn hit(&self, x: f32, y: f32) -> Option<u32> {
        if !Rect::new(0., 0., self.width, self.height).contains(x, y) { return None; }
        let index = self.topmost(|i| self.nodes.get(i).is_some_and(|node| node.contains(x, y)))?;
        Some(index as u32)
    }

    /// The press target after rectangular and rounded clipping, before transforms.
    pub fn hit_pressable(&self, screen: &Screen<'_>, x: f32, y: f32) -> Option<u32> {
        if !Rect::new(0., 0., self.width, self.height).contains(x, y) { return None; }
        // A clipped corner can expose a sibling, so reject it during the search.
        let hit = self.topmost(|i| {
            self.nodes.get(i).is_some_and(|laid| laid.contains(x, y))
                && self.inside_corners(screen, i, x, y)
        })?;
        screen.pressable(hit as u32)
    }

    fn inside_corners(&self, screen: &Screen<'_>, mut i: usize, x: f32, y: f32) -> bool {
        while let Some(node) = screen.nodes.get(i) {
            let style = &node.style;
            if style.clip {
                let radii = style.corners.unwrap_or([style.corner_radius; 4]);
                if radii.iter().any(|&r| r > 0.) {
                    let Some(laid) = self.nodes.get(i) else { return false };
                    if !inside_corner(laid.rect, radii, x, y) { return false; }
                }
            }
            if node.parent as usize == i { return true; }
            i = node.parent as usize;
        }
        false
    }
}

// LayoutNode::contains has already checked the cumulative rectangular clip.
fn inside_corner(rect: Rect, radii: [f32; 4], x: f32, y: f32) -> bool {
    if let Some(viewport) = inuit_inaug::viewport() {
        return viewport.rounded([rect.x, rect.y, rect.w, rect.h], radii, x, y);
    }
    let r = match (x < rect.x + rect.w * 0.5, y < rect.y + rect.h * 0.5) {
        (true, true) => radii[0],
        (false, true) => radii[1],
        (false, false) => radii[2],
        (true, false) => radii[3],
    }.min(rect.w.min(rect.h) * 0.5);
    let dx = x - x.max(rect.x + r).min(rect.right() - r);
    let dy = y - y.max(rect.y + r).min(rect.bottom() - r);
    dx * dx + dy * dy <= r * r
}

/// Lays a screen out in a rectangle of `width` by `height` device pixels.
pub fn layout<'a>(
    screen: &Screen<'_>,
    width: f32,
    height: f32,
    text: &mut impl TextMeasurer,
    scratch: &mut Scratch<'a>,
) -> Result<Layout<'a>, Full> {
    layout_cached(screen, width, height, text, scratch, &mut [], &[])
}

/// Measurements and the last placement of one subtree. The caller resets
/// this entry and its ancestors when any input to the subtree changes.
#[derive(Clone, Default)]
pub struct Memo {
    // Intrinsic size, remaining row, whole row and final cross-axis probe.
    probes: [Option<Cached>; PROBES],
    placement: Option<(Constraint, Constraint, Option<Rect>)>,
    // Keep the operands of (parent + inset) + offset, not the difference
    // of rounded screen positions. Fractional scrolling must not drift.
    offset: (f32, f32),
    replay: Replay,
    room: Option<f32>,
    min_width: Option<f32>,
    // Caret, anchor and the two ends of an input method's marked text.
    pens: [Option<(usize, f32)>; 4],
    warnings: [Option<WarningKind>; 2],
    reused: bool,
}

#[derive(Clone, Copy, Default)]
enum Replay {
    #[default]
    None,
    Stack,
    Text { dx: f32, dy: f32 },
}

impl Memo {
    /// Moving a caret changes placement but not the field's measurements.
    pub fn invalidate_caret(&mut self) {
        self.placement = None;
    }

    /// A projected position changed without invalidating fractional layout.
    pub fn invalidate_paint(&mut self) {
        self.reused = false;
    }

    /// The previous placement (including all glyphs) was taken unchanged.
    pub fn reused(&self) -> bool {
        self.reused
    }
}

/// Like [`layout`], with caller-owned entries and the corresponding nodes
/// of the last successful layout. Reset entries on a font change or error.
/// The result borrows only scratch, never the previous frame.
pub fn layout_cached<'a>(
    screen: &Screen<'_>,
    width: f32,
    height: f32,
    text: &mut impl TextMeasurer,
    scratch: &mut Scratch<'a>,
    memo: &mut [Memo],
    previous: &[LayoutNode<'_>],
) -> Result<Layout<'a>, Full> {
    layout_from(screen, width, height, text, scratch, memo, previous.len(), Previous::Copy(previous))
}

/// Like [`layout_cached`], but lend the previous glyphs and cells to the
/// result instead of copying them into scratch. Their backing storage must
/// outlive the frame; the slice of node descriptors itself need not.
pub fn layout_cached_borrowed<'a>(
    screen: &Screen<'_>,
    width: f32,
    height: f32,
    text: &mut impl TextMeasurer,
    scratch: &mut Scratch<'a>,
    memo: &mut [Memo],
    previous: &[LayoutNode<'a>],
) -> Result<Layout<'a>, Full> {
    layout_cached_by(screen, width, height, text, scratch, memo, previous.len(), &|i| previous[i])
}

/// Like [`layout_cached_borrowed`], for hosts that store layout and runs
/// separately. Read only the descriptors needed by this pass. `previous`
/// must supply the last layout at every index below `count`.
pub fn layout_cached_by<'a>(
    screen: &Screen<'_>,
    width: f32,
    height: f32,
    text: &mut impl TextMeasurer,
    scratch: &mut Scratch<'a>,
    memo: &mut [Memo],
    count: usize,
    previous: &dyn Fn(usize) -> LayoutNode<'a>,
) -> Result<Layout<'a>, Full> {
    layout_from(screen, width, height, text, scratch, memo, count, Previous::Borrow(previous))
}

enum Previous<'p, 'a> {
    Copy(&'p [LayoutNode<'p>]),
    Borrow(&'p dyn Fn(usize) -> LayoutNode<'a>),
}

impl<'p, 'a: 'p> Previous<'p, 'a> {
    fn get(&self, index: usize) -> Option<LayoutNode<'p>> {
        match self {
            Self::Copy(nodes) => nodes.get(index).copied(),
            Self::Borrow(read) => Some(read(index)),
        }
    }
}

fn layout_from<'a>(
    screen: &Screen<'_>,
    width: f32,
    height: f32,
    text: &mut impl TextMeasurer,
    scratch: &mut Scratch<'a>,
    memo: &mut [Memo],
    previous_count: usize,
    previous: Previous<'_, 'a>,
) -> Result<Layout<'a>, Full> {
    let count = screen.nodes.len();
    // A partial snapshot cannot supply all the children of a cache hit.
    let previous = if previous_count != count || memo.len() != count {
        memo.fill(Memo::default());
        Previous::Copy(&[])
    } else { previous };
    let nodes = scratch.filled(count, LayoutNode {
        rect: Rect::ZERO, clip: None, scroll: 0.0, scroll_max: 0.0,
        text: None, plain_cells: &[], text_origin: (0.0, 0.0), caret: None,
    })?;
    // A miss already updates the memo's probes. Only nodes without a memo
    // need a separate table for this pass.
    let cache = scratch.filled(count.saturating_sub(memo.len()), [None; PROBES])?;
    // The text of each node as it was last laid out in this pass, with the room
    // it was laid out for. Each stack around a text asks for it at its own
    // width and again at the room the stack has, so a node keeps its last rooms.
    // Reserve paragraph maps only for text. Four copies of an empty text
    // layout on every container would exhaust the arena on long lists.
    let texts = scratch.init_with(count, |_| TextProbes::default())?;
    let mut warnings = ScratchVec::<Warning>::new(scratch)?;
    let mut placer = Placer { screen, nodes: &mut *nodes, cache, texts, flex: &mut [], grid_tables: grid::Tables::default(),
        fixed_row: None,
        warnings: &mut warnings, text, measuring: false, memo, previous };
    placer.place(0, Constraint::Fixed(width), Constraint::Fixed(height), 0.0, 0.0, None, scratch)?;
    let paint_indices = if tree_order(screen.nodes) {
        let indices = scratch.filled(count, 0u32)?;
        let visits = paint_order(screen.nodes, true).filter(|&(_, leaving)| !leaving);
        for (slot, (index, _)) in indices.iter_mut().zip(visits) {
            *slot = index as u32;
            if let Some(node) = screen.nodes.get(index)
                && matches!(node.kind, Kind::Scroll | Kind::List)
            {
                placer.include_overlaps(index, node);
            }
        }
        indices
    } else { &mut [][..] };
    drop(placer);
    Ok(Layout { nodes, paint_indices, warnings: warnings.into_slice(), width, height })
}

/// Siblings are stored together. Groups, overlays and negative margins
/// must finish each sibling's descendants before starting the next sibling.
pub fn tree_order(nodes: &[Node<'_>]) -> bool {
    nodes.iter().any(|n| {
        let m = n.style.margin;
        n.style.overlay || n.style.isolated() || m.left < 0. || m.right < 0. || m.top < 0. || m.bottom < 0.
    })
}

/// Visit nodes in draw order, reporting an exit only for isolated groups.
pub fn paint_order<'a>(nodes: &'a [Node<'_>], grouped: bool) -> impl Iterator<Item = (usize, bool)> + 'a {
    let (mut index, mut leaving) = (0usize, false);
    core::iter::from_fn(move || loop {
        let node = nodes.get(index)?;
        let event = (index, leaving);
        if !grouped {
            index += 1;
        } else if !leaving && node.child_count != 0 {
            index = node.first_child as usize;
        } else if !leaving {
            leaving = true;
        } else if index == 0 {
            return None;
        } else if nodes.get(node.parent as usize)?.children().contains(&(index as u32 + 1)) {
            index += 1;
            leaving = false;
        } else {
            index = node.parent as usize;
        }
        if !event.1 || node.style.isolated() { return Some(event); }
    })
}

/// How many sizes measured under different constraints, and how many text
/// layouts made for different rooms, a node keeps during one pass. A stack
/// asks for a child at its own size and again at the room the stack has.
const PROBES: usize = 4;
const ROOMS: usize = 4;

#[derive(Default)]
struct TextProbes<'a> {
    rooms: Option<&'a mut [Option<(f32, TextLayout<'a>)>; ROOMS]>,
    // The same field and font are measured at several widths in one pass.
    missing_accent: Option<bool>,
}

/// A size that was measured for one node under one set of constraints.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cached {
    width: Constraint,
    height: Constraint,
    size: (f32, f32),
}

/// The size along the main axis decided for one child of a stack.
#[derive(Clone, Copy, Debug)]
struct Child {
    index: u32,
    main: f32,
    /// The stack offers the same cross-axis room in every pass.
    cross: Constraint,
}

struct FixedRow<'a> {
    index: u32,
    room: f32,
    plan: &'a [Child],
    sizes: &'a [(f32, f32)],
}

struct WrappedLines<'a> {
    lines: ScratchVec<'a, (u32, f32, f32)>,
    breaks: usize,
    widest: f32,
    heights: f32,
    tallest: f32,
    widths: f32,
}

/// Freeze only the children that reach their maximum this round. The other
/// bases stay unchanged until their final shares are known.
fn grow_children(plan: &mut [Child], limits: &mut [(f32, f32)], mut left: f32) {
    while left > 0.0 {
        let total: f64 = limits.iter().map(|&(_, grow)| f64::from(grow)).sum();
        if total == 0.0 { return; }
        let fraction = f64::from(left) / total;
        let mut frozen = false;
        for (child, (max, grow)) in plan.iter_mut().zip(limits.iter_mut()) {
            if *grow > 0.0 && fraction * f64::from(*grow) >= f64::from(*max - child.main) {
                left -= *max - child.main;
                child.main = *max;
                *grow = 0.0;
                frozen = true;
            }
        }
        if !frozen {
            for (child, &(_, grow)) in plan.iter_mut().zip(limits.iter()) {
                child.main += (fraction * f64::from(grow)) as f32;
            }
            return;
        }
    }
}

/// Freeze children at their minima and divide the remaining shortage again.
/// Until a child freezes, its main size is still its original basis. Multiply
/// in f64 so even a large finite factor times a size stays finite.
fn shrink_children(plan: &mut [Child], limits: &mut [(f32, f32)], mut deficit: f32) -> f32 {
    let weight = |child: &Child, factor: f32| f64::from(child.main) * f64::from(factor);
    loop {
        let total: f64 = plan.iter().zip(limits.iter()).map(|(c, &(_, factor))| weight(c, factor)).sum();
        if total == 0.0 {
            return deficit;
        }
        let fraction = f64::from(deficit) / total;
        let mut frozen = false;
        for (child, (min, factor)) in plan.iter_mut().zip(limits.iter_mut()) {
            if *factor > 0.0 && fraction * weight(child, *factor) >= f64::from(child.main - *min) {
                deficit -= child.main - *min;
                child.main = *min;
                *factor = 0.0;
                frozen = true;
            }
        }
        if !frozen {
            for (child, &(_, factor)) in plan.iter_mut().zip(limits.iter()) {
                child.main -= (fraction * weight(child, factor)) as f32;
            }
            return 0.0;
        }
    }
}

/// Reference for inuit-layout-share. A floor can force another child below
/// its ceiling, so freeze only the side that the net adjustment favors.
fn share_children(words: &mut [[usize; 3]], room: f32) {
    if inuit_inaug::shrink().is_some_and(|inaug| inaug.share(words, room)) { return; }
    let number = |bits: usize| f64::from(f32::from_bits(bits as u32));
    let mut room = f64::from(room);
    while room > 0.0 {
        let total: f64 = words.iter().map(|w| number(w[2])).sum();
        if total == 0.0 { break; }
        let unit = room / total;
        let share = |w: &[usize; 3]| {
            let [low, high, weight] = w.map(number);
            let raw = unit * weight;
            let size = raw.max(low).min(high);
            (size, size - raw)
        };
        let change: f64 = words.iter().filter(|w| number(w[2]) > 0.0).map(|w| share(w).1).sum();
        for w in words.iter_mut().filter(|w| number(w[2]) > 0.0) {
            let (size, adjustment) = share(w);
            if change == 0.0 || (change > 0.0 && adjustment > 0.0) || (change < 0.0 && adjustment < 0.0) {
                w[0] = (size as f32).to_bits() as usize;
                w[2] = 0;
                room -= size;
            }
        }
        if change == 0.0 { break; }
    }
}

/// Positive room grows a capped stack; negative room shrinks it. Keep the
/// order of flexible children when skipping fixed siblings in long stacks.
fn distribute<'a>(scratch: &mut Scratch<'a>, flex: &mut &'a mut [[usize; 3]], plan: &mut [Child], limits: &[(f32, f32)], room: f32) -> Option<f32> {
    let inaug = inuit_inaug::shrink()?;
    let mut local = [[0usize; 3]; 8];
    let small = plan.len() <= local.len();
    if !small && room > 0.0 {
        return None;
    }
    let active = limits.iter().enumerate().filter(|(_, (_, factor))| *factor > 0.0);
    let count = if small { plan.len() } else { active.clone().count() };
    let triple = |at: usize| {
        let (limit, factor) = limits[at];
        [plan[at].main, limit, factor].map(|v| v.to_bits() as usize)
    };
    if count < plan.len() {
        let words = if let Some(words) = local.get_mut(..count) {
            words
        } else {
            if flex.len() < count {
                *flex = scratch.filled(count, [0usize; 3]).ok()?;
            }
            &mut flex[..count]
        };
        for (word, (at, _)) in words.iter_mut().zip(active.clone()) {
            *word = triple(at);
        }
        let left = inaug.shrink_of(words, -room)?;
        for ((at, _), &[main, _, _]) in active.zip(words.iter()) {
            plan[at].main = f32::from_bits(main as u32);
        }
        return Some(left);
    }
    let words = if count > local.len() && count > flex.len() {
        *flex = scratch.init_with(count, triple).ok()?;
        &mut **flex
    } else {
        let words = local.get_mut(..count).unwrap_or_else(|| &mut flex[..count]);
        for (at, word) in words.iter_mut().enumerate() {
            *word = triple(at);
        }
        words
    };
    let left = if room > 0.0 {
        inaug.grow_of(words, room)?
    } else {
        inaug.shrink_of(words, -room)?
    };
    for (child, &[main, _, _]) in plan.iter_mut().zip(words.iter()) {
        child.main = f32::from_bits(main as u32);
    }
    Some(left)
}

struct Placer<'p, 'a, T: TextMeasurer> {
    screen: &'p Screen<'p>,
    nodes: &'p mut [LayoutNode<'a>],
    /// The last sizes measured for each node, each under one pair of constraints.
    cache: &'p mut [[Option<Cached>; PROBES]],
    /// The text of each node as it was last laid out in this pass, and the
    /// room it was laid out for.
    texts: &'p mut [TextProbes<'a>],
    /// A distribution finishes before placement recurses, so all stacks can share these triples.
    flex: &'a mut [[usize; 3]],
    grid_tables: grid::Tables<'a>,
    fixed_row: Option<FixedRow<'a>>,
    memo: &'p mut [Memo],
    previous: Previous<'p, 'a>,
    warnings: &'p mut ScratchVec<'a, Warning>,
    text: &'p mut T,
    /// True while a node is measured for its size. A warning found there may
    /// not hold where the node is finally placed, so none is kept.
    measuring: bool,
}

/// The size of a node that the caller fixed, and `None` for any other size.
pub fn fixed(size: Size) -> Option<f32> {
    match size {
        Size::Points(value) => Some(value),
        _ => None,
    }
}

/// The room between the edge of a box and its content: the padding of the box
/// and its border, which lies inside the box and takes room from it.
fn inset(style: &Style) -> Edges {
    let Edges { top, right, bottom, left } = style.padding;
    let padding = [top, right, bottom, left];
    let borders = style.borders();
    let [top, right, bottom, left] = inuit_inaug::inset_of(padding, borders)
        .unwrap_or_else(|| core::array::from_fn(|i| padding[i] + borders[i]));
    Edges { top, right, bottom, left }
}

fn final_box(style: &Style, x: f32, y: f32, w: f32, h: f32) -> Rect {
    let (w, h) = inuit_inaug::box_size_of(w, h, style.min_width, style.min_height, style.max_width, style.max_height)
        .unwrap_or_else(|| {
            let w = clamp(w, style.min_width, style.max_width);
            let h = clamp(h, style.min_height, style.max_height);
            // f32::max may keep either sign on a zero tie.
            (if w > 0.0 { w } else { 0.0 }, if h > 0.0 { h } else { 0.0 })
        });
    Rect::new(x, y, w, h)
}

/// Clamped outer bound and non-negative inner room for one stack axis:
/// `(fixed, limit, inner, stack)`.
fn stack_bounds(
    fixed: Option<f32>,
    limit: Option<f32>,
    min: f32,
    max: f32,
    inset: f32,
) -> (Option<f32>, Option<f32>, Option<f32>, Option<f32>) {
    inuit_inaug::stack_bounds_of(fixed, limit, min, max, inset).unwrap_or_else(|| {
        let fixed = fixed.map(|value| clamp(value, min, max));
        let limit = fixed.or_else(|| limit.map(|value| min_bound(value, max)));
        let inner = limit.map(|value| (value - inset).max(0.).abs());
        (fixed, limit, inner, fixed.and(inner))
    })
}

// Match min-bound in layout.in where f32::min can choose either operand.
fn min_bound(value: f32, bound: f32) -> f32 {
    if value == 0.0 && bound == 0.0 {
        f32::from_bits(value.to_bits() | bound.to_bits())
    } else if value.is_nan() && bound.is_nan() {
        f32::from_bits(value.to_bits() | 0x0040_0000)
    } else {
        value.min(bound)
    }
}

/// The size of a node along one axis, from the size the caller fixed for it,
/// the most the caller lets it take there, the size of its content and the
/// size it names for itself.
///
/// A node that fits its content keeps it, whatever the caller fixed. A node
/// that asks for all the room takes it: the size the caller fixed, or else the
/// most it may take. Any other node takes the size the caller fixed, or else
/// its content, and never more than the caller lets it take.
pub fn sized(own: Size, fixed: Option<f32>, limit: Option<f32>, content: f32) -> f32 {
    match own {
        Size::Fit => content,
        Size::Fill => fixed.or(limit).unwrap_or(content),
        Size::Auto | Size::Points(_) => fixed.unwrap_or_else(|| limit.map_or(content, |room| min_bound(content, room))),
    }
}

/// The first of two sizes in a row and the second in a column.
pub fn along(size: (f32, f32), axis: Axis) -> f32 {
    match axis {
        Axis::Row => size.0,
        Axis::Column => size.1,
    }
}

/// The second of two sizes in a row and the first in a column.
pub fn across(size: (f32, f32), axis: Axis) -> f32 {
    match axis {
        Axis::Row => size.1,
        Axis::Column => size.0,
    }
}

/// The constraint on the width from those on the main axis and on the other.
pub fn width_of(axis: Axis, main: Constraint, cross: Constraint) -> Constraint {
    match axis {
        Axis::Row => main,
        Axis::Column => cross,
    }
}

/// The constraint on the height from those on the main axis and on the other.
pub fn height_of(axis: Axis, main: Constraint, cross: Constraint) -> Constraint {
    match axis {
        Axis::Row => cross,
        Axis::Column => main,
    }
}

/// The limit of a constraint, for a node that is not fixed to a size.
/// The limit of a constraint, for a node that is not fixed to a size.
pub fn limit_of(value: Constraint) -> Option<f32> {
    match value {
        Constraint::Fixed(value) | Constraint::AtMost(value) => Some(value.max(0.0)),
        Constraint::Content => None,
    }
}

fn fixed_main_of(node: &Node<'_>, axis: Axis) -> Option<f32> {
    match axis {
        Axis::Row => fixed_through(node.style.width),
        Axis::Column => fixed_through(node.style.height),
    }
}

#[cfg(test)]
thread_local! {
    static ROOM_PROBES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn column_checks_remaining_room_only_for_the_scroller() {
    let ir = br#"{"version":7,"root":[
        {"kind":"stack","axis":"column","children":[{"kind":"spacer","style":{"height":23}}]},
        {"kind":"scroll","axis":"column","children":[{"kind":"spacer","style":{"height":120}}]}
    ]}"#;
    let mut bytes = [0; 32768];
    let scratch = &mut Scratch::new(&mut bytes);
    let screen = inuit_core::read_view_ir(ir, None, 1., scratch).expect("screen");
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let face = inuit_text::Face::new(font, 0, 400).expect("font");
    ROOM_PROBES.set(0);
    let laid = layout(&screen, 100., 80., &mut inuit_text::SingleFace(&face), scratch).expect("layout");
    let heights: Vec<_> = laid.nodes.iter().skip(1).take(2).map(|n| n.rect.h).collect();
    assert_eq!(heights, [23., 57.]);
    assert_eq!(ROOM_PROBES.get(), 1);
}

/// How many gaps lie between `count` children.
pub fn gaps(count: usize) -> f32 {
    if count > 1 { count as f32 - 1.0 } else { 0.0 }
}

/// Reads the token of a class that names a gap, as `4`, `px`, `[1.5rem]` or
/// `[2px]`, and gives the gap in points.
pub fn gap_points(token: &str) -> Option<f32> {
    if token == "px" {
        return Some(1.0);
    }
    if let Some(inner) = token.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        if let Some(rem) = inner.strip_suffix("rem") {
            return Some(rem.parse::<f32>().ok()? * 16.0);
        }
        return inner.strip_suffix("px").unwrap_or(inner).parse().ok();
    }
    Some(token.parse::<f32>().ok()? * 4.0)
}

const CENTER_OVERFLOW: &str = "inuit-center-overflow";

/// Layout reads these classes after lowering. A snapshot that drops the
/// original classes cannot reconstruct this node's geometry from Style alone.
pub fn uses_layout_classes(node: &Node<'_>, scale: f32) -> bool {
    let mut gap = false;
    for class in node.classes.iter().filter_map(|c| c.str()) {
        if class == CENTER_OVERFLOW || class == "grid" || class.starts_with("col-") || class.starts_with("row-") {
            return true;
        }
        gap |= class.starts_with("gap-");
    }
    // Crepus already writes ordinary uniform gaps into spacing.
    gap && stack_gaps_through(node, scale) != (node.spacing, node.spacing)
}

// View IR has one spacing in device pixels. Directional and arbitrary gaps
// survive lowering only in the ordered classes, still in points.
/// The gaps across and along the main axis of a stack, from its spacing and
/// from the classes that name a gap.
pub fn stack_gaps(node: &Node<'_>, scale: f32) -> (f32, f32) {
    let mut gaps = (node.spacing, node.spacing);
    for class in node.classes {
        let Some(value) = class.str().and_then(|s| s.strip_prefix("gap-")) else { continue };
        let (axis, token) = match value.split_once('-') {
            Some((axis @ ("x" | "y"), token)) => (axis, token),
            _ => ("", value),
        };
        let Some(points) = gap_points(token) else { continue };
        let pixels = points * scale;
        if !pixels.is_finite() || pixels < 0.0 {
            continue;
        }
        match axis {
            "x" => gaps.0 = pixels,
            "y" => gaps.1 = pixels,
            _ => gaps = (pixels, pixels),
        }
    }
    gaps
}

impl<'p, 'a, T: TextMeasurer> Placer<'p, 'a, T> {
    /// The node at a position, lent by the screen. A node is large, and a
    /// stack asks for each of its children several times, so none is copied.
    fn node(&self, index: u32) -> Option<&'p Node<'p>> {
        (*self.screen).node(index)
    }

    fn warn(&mut self, node: u32, kind: WarningKind, scratch: &mut Scratch<'a>) -> Result<(), Full> {
        if self.measuring {
            return Ok(());
        }
        let known = self.warnings.as_slice().iter().any(|warning| warning.node == node && warning.kind == kind);
        if !known {
            self.warnings.push(scratch, Warning { node, kind })?;
            if let Some(entry) = self.memo.get_mut(node as usize) {
                if let Some(slot) = entry.warnings.iter_mut().find(|slot| slot.is_none()) {
                    *slot = Some(kind);
                }
            }
        }
        Ok(())
    }

    /// The longest word survives a cached measurement even when no glyphs
    /// have been placed for this frame yet.
    fn longest_word(&self, index: u32) -> f32 {
        let at = index as usize;
        self.memo.get(at).and_then(|m| m.min_width)
            .or_else(|| self.nodes.get(at)?.text.map(|t| t.min_width)).unwrap_or(0.0)
    }

    // Keep the eight triples off the recursive guest frame. Distribution
    // finishes before the next child is measured or placed.
    #[cfg_attr(target_os = "none", inline(never))]
    fn share_room(&mut self, plan: &mut [Child], row: bool, room: f32, scratch: &mut Scratch<'a>) -> Result<(), Full> {
        let count = plan.len();
        let mut local = [[0usize; 3]; 8];
        let words = if let Some(words) = local.get_mut(..count) {
            words
        } else {
            if self.flex.len() < count { self.flex = scratch.filled(count, [0usize; 3])?; }
            &mut self.flex[..count]
        };
        // Ordinary growers keep their bases and compete only for extra room.
        let mut floors = 0.0;
        for (item, word) in plan.iter_mut().zip(words.iter_mut()) {
            let child = self.screen.node(item.index).ok_or(Full { needed: 0 })?;
            let s = &child.style;
            let max = if row { s.max_width } else { s.max_height };
            let floor = if s.flex_basis_zero && s.flex_grow > 0.0 {
                floors += item.main;
                core::mem::replace(&mut item.main, 0.0)
            } else { 0.0 };
            *word = [floor, (max - item.main).max(floor), s.flex_grow.max(0.0)].map(|v| v.to_bits() as usize);
        }
        share_children(words, room + floors);
        for (item, word) in plan.iter_mut().zip(words) {
            item.main += f32::from_bits(word[0] as u32);
        }
        Ok(())
    }

    /// After natural measurement, a wrapping label contributes its longest
    /// word even inside a stack. Keep the measured width for other layouts.
    fn min_content_width(&self, index: u32) -> Option<f32> {
        let node = self.node(index)?;
        let s = &node.style;
        let width = if node.kind == Kind::Text {
            self.longest_word(index) + inset(s).horizontal()
        } else if node.kind == Kind::Spacer {
            inset(s).horizontal()
        } else if node.kind == Kind::Stack && !s.overlay && grid::template(node).is_none() {
            let row = node.axis == Axis::Row && !s.wrap;
            let mut width = if row { stack_gaps_through(node, self.screen.scale).0 * gaps_through(node.children().len()) } else { 0.0 };
            for i in node.children() {
                let child = &self.node(i)?.style;
                let w = fixed(child.width).or_else(|| self.min_content_width(i))?;
                let child = clamp(w, child.min_width, child.max_width) + child.margin.horizontal();
                width = if row { width + child } else { width.max(child) };
            }
            width + inset(s).horizontal()
        } else {
            return None;
        };
        Some(clamp(width, s.min_width, s.max_width))
    }

    fn probes(&mut self, at: usize) -> Option<&mut [Option<Cached>; PROBES]> {
        let first = self.memo.len();
        match self.memo.get_mut(at) {
            Some(entry) => Some(&mut entry.probes),
            None => self.cache.get_mut(at - first),
        }
    }

    /// Measures a node under constraints and remembers its size. The node is
    /// placed at the origin, and that placing is thrown away, with any warning
    /// it finds: the node is laid out again where it belongs.
    fn measure(
        &mut self,
        index: u32,
        width: Constraint,
        height: Constraint,
        scratch: &mut Scratch<'a>,
    ) -> Result<(f32, f32), Full> {
        let at = index as usize;
        if let Some(probes) = self.probes(at)
            && let Some(probe) = probes.iter().flatten().find(|p| p.width == width && p.height == height)
        {
            return Ok(probe.size);
        }
        let measuring = core::mem::replace(&mut self.measuring, true);
        let size = self.place(index, width, height, 0.0, 0.0, None, scratch);
        self.measuring = measuring;
        let size = size?;
        if let Some(probes) = self.probes(at) {
            probes.rotate_right(1);
            probes[0] = Some(Cached { width, height, size });
        }
        Ok(size)
    }

    #[inline]
    fn restore_node(&mut self, index: u32, reused: bool, scratch: &mut Scratch<'a>) -> Result<(), Full> {
        let at = index as usize;
        let Some(node) = self.nodes.get_mut(at) else { return Ok(()) };
        if let Previous::Borrow(read) = self.previous {
            *node = read(at);
        } else if let Some(old) = self.previous.get(at) {
            *node = LayoutNode {
                text: old.text.map(|t| t.copy_into(scratch)).transpose()?,
                plain_cells: scratch.put_slice(old.plain_cells)?,
                ..old
            };
        }
        if let Some(entry) = self.memo.get_mut(at) {
            entry.reused = reused;
            for kind in entry.warnings.into_iter().flatten() {
                self.warnings.push(scratch, Warning { node: index, kind })?;
            }
        }
        Ok(())
    }

    // Children are grouped by parent, not contiguous by subtree. Visit them
    // in placement order so warnings retain their order as well.
    fn restore(&mut self, index: u32, scratch: &mut Scratch<'a>) -> Result<(), Full> {
        self.restore_node(index, true, scratch)?;
        if let Some(node) = self.screen.node(index) {
            for child in node.children() {
                self.restore(child, scratch)?;
            }
        }
        Ok(())
    }

    /// Lays a node out in a box with its top left at (`x`, `y`), and gives the
    /// node's size.
    fn place(
        &mut self,
        index: u32,
        width: Constraint,
        height: Constraint,
        x: f32,
        y: f32,
        clip: Option<Rect>,
        scratch: &mut Scratch<'a>,
    ) -> Result<(f32, f32), Full> {
        let Some(node) = self.node(index) else { return Ok((0.0, 0.0)) };
        if !self.measuring && let Some(entry) = self.memo.get_mut(index as usize) {
            let prior = entry.placement.replace((width, height, clip));
            entry.reused = false;
            if let Some((w, h, old_clip)) = prior
                && (w, h) == (width, height)
                && let Some(old) = self.previous.get(index as usize)
            {
                let rect = Rect { x, y, ..old.rect };
                if old.rect == rect && old_clip == clip {
                    self.restore(index, scratch)?;
                    return Ok((rect.w, rect.h));
                }
                // A moved row cannot reuse absolute draw records. Replay its
                // local plan instead of measuring and distributing space again.
                // Overflowing children can still be visible, so each receives
                // the real inherited clip, not an assumed empty rectangle.
                let replay = entry.replay;
                if !matches!(replay, Replay::None) && clip.is_some_and(|area| area.intersect(rect).is_none()) {
                    self.restore_node(index, false, scratch)?;
                    let clip = if node.style.clip { clipped_through(clip, rect) } else { clip };
                    let pad = inset(&node.style);
                    if let Some(out) = self.nodes.get_mut(index as usize) {
                        out.rect = rect;
                        out.clip = clip;
                        if let Replay::Text { dx, dy } = replay {
                            out.text_origin = (x + pad.left + dx, y + pad.top + dy);
                        }
                    }
                    for child in node.children() {
                        let Some(plan) = self.memo.get(child as usize) else { continue };
                        let Some((cw, ch, _)) = plan.placement else { continue };
                        let (dx, dy) = plan.offset;
                        self.place(child, cw, ch, x + pad.left + dx, y + pad.top + dy, clip, scratch)?;
                    }
                    return Ok((rect.w, rect.h));
                }
            }
            entry.replay = Replay::None;
            entry.warnings = [None; 2];
        }
        let style = &node.style;
        let fixed_width = match width {
            Constraint::Fixed(value) => Some(value),
            _ => None,
        };
        let fixed_height = match height {
            Constraint::Fixed(value) => Some(value),
            _ => None,
        };
        let (limit_width, limit_height) = (limit_through(width), limit_through(height));
        let leaf = |(w, h)| final_box(style, x, y, w, h);
        let rect = match node.kind {
            Kind::Text | Kind::Input => leaf(self.text(node, index, fixed_width, fixed_height, limit_width, limit_height, x, y, scratch)?),
            Kind::Spacer => leaf((
                fixed_width.or(fixed_through(style.width)).unwrap_or(0.0),
                fixed_height.or(fixed_through(style.height)).unwrap_or(0.0),
            )),
            Kind::Image => {
                let (width, height) = if node.src.starts_with("path:") {
                    match (fixed_width, fixed_height) {
                        (Some(w), Some(h)) => (w, h),
                        _ => self.text.image_size(node.src).unwrap_or((0., 0.)),
                    }
                } else if let Some(image) = self.screen.images.iter().find(|image| image.name == node.src) {
                    (image.width as f32, image.height as f32)
                } else {
                    self.text.image_size(node.src).unwrap_or((0.0, 0.0))
                };
                leaf((fixed_width.unwrap_or(width), fixed_height.unwrap_or(height)))
            }
            Kind::Divider => {
                let thickness = if style.border_width > 0.0 { style.border_width } else { 1.0 };
                if node.axis == Axis::Row {
                    leaf((fixed_width.unwrap_or(0.0), thickness))
                } else {
                    leaf((thickness, fixed_height.unwrap_or(0.0)))
                }
            }
            Kind::Stack | Kind::Button | Kind::Scroll | Kind::List | Kind::ListItem => {
                let (w, h) = self.stack(node, index, fixed_width, fixed_height, limit_width, limit_height, x, y, clip, scratch)?;
                Rect::new(x, y, w, h)
            }
        };
        let clip = if style.clip { clipped_through(clip, rect) } else { clip };
        if let Some(entry) = self.nodes.get_mut(index as usize) {
            entry.rect = rect;
            entry.clip = clip;
        }
        Ok((rect.w, rect.h))
    }

    /// Lays out a text node.
    // Keep leaf temporaries out of every recursive placement frame on the guest.
    #[cfg_attr(target_os = "none", inline(never))]
    fn text(
        &mut self,
        node: &Node<'p>,
        index: u32,
        width: Option<f32>,
        height: Option<f32>,
        limit_width: Option<f32>,
        limit_height: Option<f32>,
        x: f32,
        y: f32,
        scratch: &mut Scratch<'a>,
    ) -> Result<(f32, f32), Full> {
        let style = node.style;
        let padding = inset(&style);
        // Apply the box limits before subtracting padding, even when the
        // stack offers more room than the text can take.
        let single_line = node.kind == Kind::Input && !node.multiline;
        let room = if single_line {
            f32::INFINITY
        } else {
            let limit = clamp(limit_width.unwrap_or(f32::INFINITY), style.min_width, style.max_width);
            (limit - padding.horizontal()).max(0.0)
        };
        let align = match style.text_align { Align::Start | Align::Stretch => 0, Align::Center => 1, Align::End => 2 };
        let rtl = (align != 1 || node.kind == Kind::Input) && inuit_text::starts_right(node.text);
        let single = single_line && node.inline.is_empty()
            && !node.text.is_ascii() && self.text.plain_face().is_some();
        let run = if single && style.line_clamp == 0 { rtl::field_run(node.text, self.text.plain_face()) }
            else { rtl::FieldRun::Unsupported };
        let mixed = !matches!(run, rtl::FieldRun::Simple | rtl::FieldRun::Unsupported);
        let plain_field_rows = !self.measuring && node.multiline && node.kind == Kind::Input && node.inline.is_empty()
            && self.text.plain_face().is_some();
        let rtl_field = plain_field_rows && rtl;
        let hebrew_rows = rtl_field && node.text.chars().all(|ch| matches!(ch, 'א'..='ת'));
        let rows = if plain_field_rows && !hebrew_rows && style.line_clamp == 0 && node.text.as_bytes().contains(&0xd7) {
            rtl::MixedRows::new(node.text, rtl, style.letter_spacing)
        } else { None };
        let mixed_rows = rows.is_some();
        // With a one-line clamp the visible row can hide a suffix.
        let joined = rtl_field && !hebrew_rows && style.line_clamp != 1 && node.text.contains('\u{200d}');
        let joined_row = joined && rtl::field_run(node.text, self.text.plain_face()) == rtl::FieldRun::Controls;
        let accent_rows = joined && self.text.plain_face().is_some_and(|face| inuit_text::joined_accent(node.text, face));
        let visual_rows = hebrew_rows || mixed_rows || joined_row || accent_rows;
        let plain_rtl = (single && (rtl || mixed)) || visual_rows;
        let probes = &mut self.texts[index as usize];
        let accent = if (single && !plain_rtl && style.line_clamp == 0)
            || (node.multiline && node.kind == Kind::Input && node.inline.is_empty() && !node.text.is_ascii()) {
            self.text.plain_face().and_then(|face| missing_accent(face, node, &mut probes.missing_accent))
        } else { None };
        let mut borrowed = None;
        let old = self.memo.get_mut(index as usize).and_then(|entry| {
            let same = entry.room == Some(room);
            if !self.measuring {
                entry.room = Some(room);
            }
            // Mixed rows can recover the missing map from the saved baselines.
            // Other visual runs still need a fresh logical measurement.
            if !same { return None; }
            let prev = match self.previous {
                Previous::Borrow(read) => *borrowed.insert(read(index as usize)),
                Previous::Copy(nodes) => *nodes.get(index as usize)?,
            };
            if plain_rtl && !mixed_rows && prev.plain_cells.is_empty() { return None; }
            Some((prev.text?, prev.plain_cells))
        });
        // A text that was laid out in this pass for this room keeps its glyphs.
        // Each stack around it measures it again, and that lays it out no
        // second time.
        let slot = &mut probes.rooms;
        let kept = slot.as_ref().and_then(|rooms| rooms.iter().flatten().find_map(|(kept, laid)| (*kept == room).then_some(*laid)));
        // Single-line inputs always measure at infinite room. The first probe
        // already left visual glyphs, their word width and stops on the node.
        let placed = self.nodes.get(index as usize).filter(|_| single_line)
            .and_then(|n| n.text.map(|text| (text, n.plain_cells)));
        let mut laid = match (placed, old) {
            (Some((text, _)), _) => text,
            (_, Some((t, _))) => match borrowed.and_then(|saved| saved.text) {
                Some(saved) => saved,
                None => t.copy_into(scratch)?,
            },
            (_, None) => match kept {
                Some(laid) => laid,
                None => {
                    #[cfg(not(target_os = "none"))]
                    let inline = !node.inline.is_empty() || node.multiline || (node.kind == Kind::Input && !node.text.is_ascii());
                    #[cfg(target_os = "none")]
                    let inline = !node.inline.is_empty();
                    let missing_mark = node.kind == Kind::Text && !node.text.is_ascii()
                        && self.text.plain_face().is_some_and(|face| node.text.chars()
                            .any(|ch| matches!(ch, '\u{300}'..='\u{36f}') && face.glyph(ch) == 0));
                    let laid = if let Some(span) = &accent {
                        measure_accent(self.text, node, span, room, scratch)?
                    } else if inline || missing_mark {
                        self.text.measure_inline(&node, room, scratch)?
                    } else if let Some(measured) = self.text.measure_at(index, node, room, scratch) {
                        measured?
                    } else if style.line_height.is_some() || style.line_clamp != 0
                        || style.axes != Default::default() || style.letter_spacing != 0. {
                        self.text.measure_styled(node.text, &style, room, scratch)?
                    } else {
                        self.text.measure(node.text, style.font_size, style.font_weight, style.family, room, scratch)?
                    };
                    if !single_line {
                        let rooms = match slot {
                            Some(rooms) => rooms,
                            None => slot.insert(scratch.filled(ROOMS, None)?.first_chunk_mut().unwrap()),
                        };
                        rooms.rotate_right(1);
                        rooms[0] = Some((room, laid));
                    }
                    laid
                }
            },
        };
        // A missing joiner can advance the plain pen onto another row. Replay
        // the complete run, never the wrapped or ellipsized glyph sequence.
        let unwrapped = if joined_row && laid.lines > 1 && laid.cells().is_empty() && old.is_none() {
            Some(self.text.measure_styled(node.text, &style, f32::INFINITY, scratch)?)
        } else { None };
        let visual = if let Some((_, cells)) = placed {
            cells
        } else if plain_rtl && (laid.lines == 1 || visual_rows) && laid.cells().is_empty() && let Some(face) = self.text.plain_face() {
            // Previous frames already have visual glyphs. Measurements from
            // the guest's font cache are still in logical order.
            if let Some(rows) = rows && old.is_none_or(|(_, cells)| cells.is_empty()) {
                rtl::mixed_rows(face, node, &mut laid, rows, old.is_some(), room, scratch)?
            } else if let Some((_, cells)) = old {
                match borrowed {
                    Some(saved) => saved.plain_cells,
                    None => scratch.put_slice(cells)?,
                }
            } else if accent_rows {
                let logical = inuit_text::plain_cells(face, node.text, &style, room, scratch)?;
                rtl::accent_rows(face, node, &mut laid, logical, scratch)?
            } else if hebrew_rows {
                match rtl::hebrew_rows(face, node, &mut laid, scratch)? {
                    Some(cells) => cells,
                    None => inuit_text::plain_cells(face, node.text, &style, room, scratch)?,
                }
            } else if joined_row {
                // Joining can widen the run. Only use single-row visual order
                // when the substituted glyphs still fit the measured row.
                let mut row = unwrapped.unwrap_or(laid);
                if row.glyphs.iter().all(|g| g.fallback == 0) {
                    let logical = row;
                    let cells = field_ink(face, node, &mut row, scratch)?;
                    if row.width <= room {
                        laid = row;
                        cells
                    } else { wrap_joined(face, node, logical, cells, room, &mut laid, scratch)? }
                } else { &[] }
            } else if mixed {
                // field_run already rejects unsupported controls and marks.
                // Missing spacing characters use this face's .notdef advance,
                // which cannot describe ink from a fallback face.
                if laid.glyphs.iter().any(|g| g.fallback != 0)
                    && (matches!(run, rtl::FieldRun::SingleMark | rtl::FieldRun::Controls) || (laid.glyphs.iter().any(|g| g.glyph == 0)
                        && node.text.split(' ').any(|word| rtl::field_run(word, Some(face)) == rtl::FieldRun::Mixed))) {
                    &[]
                } else {
                    let cells = field_ink(face, node, &mut laid, scratch)?;
                    // The plain pen may include a visible .notdef for an
                    // invisible character, or omit a directional mark's gap.
                    if run == rtl::FieldRun::Controls && !inuit_text::starts_right(node.text)
                        && let Some(last) = cells.iter().rfind(|c| !matches!(node.text.as_bytes()[c.start], b' ' | b'\t')) {
                        let gap = if node.text.ends_with([' ', '\t']) { style.letter_spacing } else { 0. };
                        laid.width = (last.right - gap).max(0.);
                    }
                    cells
                }
            } else if let Some(cell_count) = rtl::simple_cells(node.text, laid.glyphs.len()) {
                rtl::place(face, node, &mut laid, cell_count, scratch)?
            } else { &[] }
        } else { &[] };
        // The longest word is independent of the width used to break lines.
        if let Some(entry) = self.memo.get_mut(index as usize) {
            entry.min_width = Some(laid.min_width);
        }
        let w = sized_through(style.width, width, limit_width, laid.width + padding.horizontal());
        let w = clamp(w, style.min_width, style.max_width);
        let h = sized_through(style.height, height, limit_height, laid.height + padding.vertical());
        let inner_w = w - padding.horizontal();
        let inner_h = clamp(h, style.min_height, style.max_height) - padding.vertical();
        if overflows(laid.width, inner_w) && node.kind != Kind::Input {
            self.warn(index, WarningKind::TextWiderThanBox, scratch)?;
        }
        if !node.multiline && overflows(laid.height, inner_h) {
            self.warn(index, WarningKind::TextTallerThanBox, scratch)?;
        }
        // The caret of an input keeps the text in view: a text wider than the
        // field is shifted left so that the caret is at the right edge of the
        // field.
        let (mut caret, mut shift) = (None, 0.0f32);
        let pairs = !self.measuring && (node.kind == Kind::Input || !node.inline.is_empty()) && visual.is_empty()
            && self.text.plain_face().is_some() && inuit_text::has_latin_pair(node.text);
        let plain_cells = if !self.measuring && laid.cells().is_empty() && !node.text.is_empty() {
            let linked = node.inline.iter().any(|run| run.link.is_some());
            let non_ascii = !node.inline.is_empty() && !node.text.is_ascii();
            let clamped = !node.inline.is_empty() && style.line_clamp != 0;
            let accents = || non_ascii && inuit_text::accent_cells(node.text, laid.glyphs.len());
            // An offset between a base and its accent needs the full cell:
            // the caret snaps back, but a selection covers the whole glyph.
            let split_accent = single && visual.is_empty() && node.caret.is_some_and(|held| {
                let at_mark = |at: usize| matches!(node.text.get(at..).and_then(|s| s.chars().next()), Some('\u{300}'..='\u{36f}'));
                at_mark(held.selection.caret) || at_mark(held.selection.anchor)
                    || held.marked.is_some_and(|(a, b)| at_mark(a) || at_mark(b))
            });
            match self.text.plain_face() {
                _ if hebrew_rows || accent_rows || ((joined_row || mixed_rows) && !visual.is_empty()) => visual,
                Some(face) if let Some(span) = &accent => {
                    let cells = inuit_text::accent_field_cells(face, node.text, &style, span, room, scratch)?;
                    // The inline ellipsis has no source bytes and is not a field stop.
                    match cells.split_last() {
                        Some((last, text)) if last.start == node.text.len() => text,
                        _ => cells,
                    }
                }
                Some(face) if (clamped || linked) && !non_ascii
                    && let Some(ink) = inuit_inaug::printable_ink_of(node.text.as_bytes())
                    && (!clamped || !node.text.contains('.') || face.glyph('…') != 0)
                    => mixed_ink(face, node, &mut laid, room, Some(ink), scratch)?,
                Some(face) if non_ascii && (linked || clamped || node.text.chars().any(|c| matches!(c, 'א'..='ת')))
                    && (rtl::Levels::simple_label(node.text) || (rtl::Levels::marked_link(face, node.text)
                        && laid.glyphs.iter().all(|g| g.fallback == 0)))
                    && (!clamped || !node.text.contains('.') || face.glyph('…') != 0)
                    => mixed_ink(face, node, &mut laid, room, None, scratch)?,
                // A final joiner has no following glyph to delimit the last IME cell.
                Some(face) if single && visual.is_empty() && node.text.ends_with('\u{200d}')
                    && node.text.chars().all(|c| c.is_ascii_alphabetic() || c == '\u{200d}')
                    => inuit_text::plain_cells(face, node.text, &style, room, scratch)?,
                _ if !pairs && !node.multiline && !linked && !split_accent && !accents() => visual,
                // A ligature can cancel an expansion in the total glyph count.
                Some(face) if linked || accents() || (pairs && non_ascii && node.text.chars().any(|ch| face.expanded_accent(ch).is_some()))
                    => inuit_text::plain_inline_cells(face, node.text, &style, node.inline, room, scratch)?,
                Some(face) if !node.inline.is_empty() && pairs
                    => inline_ink(face, node, &laid, scratch)?,
                Some(face) if pairs && !node.multiline && style.line_clamp == 0
                    && node.text.bytes().all(|b| matches!(b, b'\t' | b' '..=b'~')) => field_ink(face, node, &mut laid, scratch)?,
                Some(face) => inuit_text::plain_cells(face, node.text, &style, room, scratch)?,
                None => plain_field(self.text, &node, &laid, scratch)?,
            }
        } else { visual };
        let extra_x = inner_w - laid.width;
        let extra_y = inner_h - laid.height;
        let (offset_x, mut offset_y) = inuit_inaug::text_origin_of(extra_x, extra_y, align, rtl, node.multiline).unwrap_or_else(|| {
            let x = match style.text_align {
                Align::Center => extra_x.max(0.) / 2.,
                Align::End if !rtl => extra_x.max(0.),
                Align::Start | Align::Stretch if rtl => extra_x.max(0.),
                _ => 0.,
            };
            let y = if style.text_align == Align::Center && !node.multiline { extra_y.max(0.) / 2. } else { 0. };
            (x, y)
        });
        let bar_width = || inuit_core::math::round(self.screen.scale.max(1.0));
        if node.multiline && let Some(held) = node.caret {
            let cells = if plain_cells.is_empty() { laid.cells() } else { plain_cells };
            // Dividing a rounded paragraph height can lose the row's last bit.
            let line = cells.first().map_or_else(|| laid.height / laid.lines.max(1) as f32, |c| c.bottom - c.top);
            // Inset the bar without moving or rewrapping the other rows.
            let right = (w - padding.left - bar_width()).max(0.) - offset_x;
            let position = |byte| {
                let at = if plain_cells.is_empty() { byte } else { inuit_core::edit::grapheme_boundary(node.text, byte) };
                let (x, row) = field_position(node.text, cells, line, at);
                (x.min(right), row)
            };
            let (cx, row) = position(held.selection.caret);
            let (anchor_x, anchor_row) = position(held.selection.anchor);
            let marked = held.marked.map_or((row, row), |(start, end)| (position(start).1, position(end).1));
            offset_y = -inuit_inaug::row_shift_of(row, anchor_row, marked, line, inner_h).unwrap_or_else(|| {
                let last = row.max(anchor_row).max(marked.0).max(marked.1);
                (last + line - inner_h).max(0.).min(row)
            });
            // Translate both row edges like the selection and preedit cells.
            // Adding the line height after scrolling can round a pixel short.
            let origin = y + padding.top + offset_y;
            caret = Some(Caret { x: cx, anchor_x, top: origin + row, bottom: origin + (row + line), marked: None });
        } else if node.kind == Kind::Text && let Some(held) = node.caret
            && let Some((cx, top, bottom)) = laid.caret_at(held.selection.caret)
        {
            let anchor_x = laid.caret_at(held.selection.anchor).map_or(cx, |a| a.0);
            let origin = y + padding.top + offset_y;
            caret = Some(Caret { x: cx, anchor_x, top: origin + top, bottom: origin + bottom, marked: None });
        } else if node.kind == Kind::Input {
            if let Some(held) = node.caret {
                let mut position = |at| if !visual.is_empty() {
                    Ok(rtl::pen(visual, boundary(node.text, at)))
                } else if !plain_cells.is_empty() {
                    let at = inuit_core::edit::grapheme_boundary(node.text, at);
                    Ok(field_position(node.text, plain_cells, laid.height, at).0)
                } else {
                    self.pen_after(index, &node, &laid, at, scratch)
                };
                let caret_x = position(held.selection.caret)?;
                // Negative tracking can move the pen before the text origin.
                // Use the padding on either side before scrolling the field.
                let bar = bar_width();
                let pen = offset_x + caret_x;
                shift = inuit_inaug::field_shift_of(pen, inner_w, padding.left, padding.right, bar).unwrap_or_else(|| {
                    if pen < 0. { return (pen + padding.left).min(0.); }
                    let room = inner_w - (bar - padding.right).max(0.0);
                    (pen - room.max(0.0)).max(0.0)
                });
                let anchor_x = position(held.selection.anchor)? - shift;
                let marked = match held.marked {
                    Some((start, end)) => {
                        let from = position(start)? - shift;
                        let to = position(end)? - shift;
                        Some((from.min(to), from.max(to)))
                    }
                    None => None,
                };
                let top = y + padding.top + offset_y;
                caret = Some(Caret { x: caret_x - shift, anchor_x, top, bottom: top + laid.height, marked });
            }
        }
        if !self.measuring && node.caret.is_none() && let Some(entry) = self.memo.get_mut(index as usize) {
            entry.replay = Replay::Text { dx: offset_x, dy: offset_y };
        }
        if let Some(entry) = self.nodes.get_mut(index as usize) {
            entry.text = Some(laid);
            entry.plain_cells = plain_cells;
            entry.text_origin = (x + padding.left + offset_x - shift, y + padding.top + offset_y);
            entry.caret = caret.map(|caret| Caret {
                x: x + padding.left + offset_x + caret.x,
                anchor_x: x + padding.left + offset_x + caret.anchor_x,
                marked: caret.marked.map(|(from, to)| (x + padding.left + offset_x + from, x + padding.left + offset_x + to)),
                ..caret
            });
        }
        Ok((w, h))
    }

    /// Where the pen is after the first `at` bytes of `text`, in device pixels.
    ///
    /// Where the character at `at` has a glyph, the pen stands where that glyph
    /// starts, with the kerning of the pair before it applied. Where neither
    /// the glyphs nor the plain face give the pen, measure the prefix with
    /// a control character after it. This adds no advance or pair kerning
    /// and keeps the spaces at the end in the measured width.
    fn pen_after(&mut self, index: u32, node: &Node<'_>, laid: &TextLayout<'_>, at: usize, scratch: &mut Scratch<'a>) -> Result<f32, Full> {
        let text = node.text;
        let at = boundary(text, at);
        if let Some(x) = self.text.input_pen(index, at) { return Ok(x); }
        let memo = self.memo.get_mut(index as usize);
        if let Some((_, x)) = memo.as_ref().and_then(|m| m.pens.iter().flatten().find(|(pos, _)| *pos == at)) {
            return Ok(*x);
        }
        let known = match text.as_bytes().get(at) {
            None | Some(b' ' | b'\t') => self.text.plain_face().and_then(|face| plain_pen(face, node, laid, at)),
            _ => laid.pen_before(text, at),
        };
        let pen = if let Some(x) = known {
            x
        } else {
            let probed = scratch.alloc(at + 1, 1)?;
            probed[..at].copy_from_slice(text[..at].as_bytes());
            probed[at] = 1;
            let probed = core::str::from_utf8(probed).map_err(|_| Full { needed: at + 1 })?;
            let width = self.text.measure_styled(probed, &node.style, f32::INFINITY, scratch)?.width;
            if at == text.len() && at != 0 && self.text.plain_face().is_some() {
                (width - node.style.letter_spacing).max(0.)
            } else { width }
        };
        if let Some(entry) = memo {
            entry.pens.rotate_right(1);
            entry.pens[0] = Some((at, pen));
        }
        Ok(pen)
    }

    // Release the batch before descending into another wrapped row in the guest.
    #[cfg_attr(target_os = "none", inline(never))]
    fn wrap_lines(&self, sizes: &[(f32, f32)], room: f32, gap_x: f32,
        scratch: &mut Scratch<'a>) -> Result<WrappedLines<'a>, Full> {
        // Keep the width without gaps for justification. The running width
        // includes gaps so fractional line breaks retain their rounding order.
        // Measurement needs only the sum of line heights. Placement remembers
        // each break, with the last line still in the running accumulators.
        let mut lines = ScratchVec::<(u32, f32, f32)>::with_capacity(scratch, 0)?;
        // A single child has no break to plan, even if it overflows.
        if sizes.len() <= 1 {
            let (widths, height) = sizes.first().copied().unwrap_or_default();
            let tallest = height.max(0.);
            return Ok(WrappedLines { lines, breaks: 0, widest: widths.max(0.), heights: 0., tallest, widths });
        }
        let mut breaks = 0;
        if let Some(wrap) = inuit_inaug::wrap_planner() {
            let mut state = [0; 5];
            let mut batch = [[0; 3]; 16];
            let mut start = 0;
            for children in sizes.chunks(batch.len()) {
                let items = &mut batch[..children.len()];
                for (item, &(w, h)) in items.iter_mut().zip(children) {
                    item[0] = word(w);
                    item[1] = word(h);
                }
                let closed = wrap(items, start, room, gap_x, &mut state);
                if !self.measuring {
                    for &[end, height, width] in &items[..closed] {
                        lines.push(scratch, (end as u32, length(height), length(width)))?;
                    }
                }
                breaks += closed;
                start += children.len();
            }
            let [used, tallest, widths, widest, heights] = state.map(length);
            return Ok(WrappedLines { lines, breaks, widest: widest.max(used), heights, tallest, widths });
        }
        let mut heights = 0.0f32;
        let mut widest = 0.0f32;
        let (mut first, mut used, mut tallest, mut widths) = (0usize, 0.0f32, 0.0f32, 0.0f32);
        for (position, &(width, height)) in sizes.iter().enumerate() {
            // A child starts a new line when the room that is left on the line
            // does not hold it and the gap before it.
            let before = if position > first { gap_x } else { 0.0 };
            if position > first && used + before + width > room + 0.01 {
                widest = widest.max(used);
                if !self.measuring {
                    lines.push(scratch, (position as u32, tallest, widths))?;
                }
                heights += tallest;
                breaks += 1;
                (first, used, tallest, widths) = (position, 0.0, 0.0, 0.0);
            }
            if position > first {
                used += gap_x;
            }
            used += width;
            widths += width;
            tallest = tallest.max(height);
        }
        Ok(WrappedLines { lines, breaks, widest: widest.max(used), heights, tallest, widths })
    }

    /// Lays out a row that wraps: its children go on one line until the room
    /// runs out, and the rest continue on the next line.
    // A wrapped row recurses too, so share the guest placement frame here as well.
    #[allow(clippy::too_many_arguments)]
    #[cfg_attr(target_os = "none", inline(always))]
    fn wrapped(
        &mut self,
        node: &Node<'p>,
        (gap_x, gap_y): (f32, f32),
        index: u32,
        plan: &[Child],
        sizes: &[(f32, f32)],
        room: f32,
        inner_cross: Option<f32>,
        fixed: (Option<f32>, Option<f32>),
        x: f32,
        y: f32,
        clip: Option<Rect>,
        scratch: &mut Scratch<'a>,
    ) -> Result<(f32, f32), Full> {
        let style = &node.style;
        let padding = inset(style);
        let WrappedLines { lines, breaks, widest, heights, tallest, widths } = self.wrap_lines(sizes, room, gap_x, scratch)?;
        let content = stack_extent(heights + tallest, gap_y, breaks + 1);
        let width = fixed.0.unwrap_or_else(|| sized_through(style.width, None, Some(room), widest) + padding.horizontal());
        let height = fixed.1.unwrap_or_else(|| sized_through(style.height, None, inner_cross, content) + padding.vertical());
        let rect = final_box(style, x, y, width, height);
        // A measurement asks for the size of the row only. Its children were
        // each measured at their final size before, so placing them here would
        // lay them out again at a position that is thrown away.
        if self.measuring || plan.is_empty() {
            return Ok((rect.w, rect.h));
        }
        let children_clip = if style.clip { clipped_through(clip, rect) } else { clip };
        if !style.clip && inner_cross.is_some_and(|room| overflows(content, room)) {
            self.warn(index, WarningKind::Overflows, scratch)?;
        }
        // Justify against the width the row took, not the limit it wrapped at.
        let inset = padding.horizontal();
        let room = inuit_inaug::inner_room_of(rect.w, inset).unwrap_or_else(|| (rect.w - inset).max(0.).abs());
        let mut top = 0.0f32;
        let mut first = 0;
        let last = (plan.len() as u32, tallest, widths);
        for (end, tallest, used) in lines.as_slice().iter().copied().chain([last]) {
            let mut cross = Self::cross_offers(node, Some(tallest), Some(tallest));
            let end = end as usize;
            let (mut cursor, gap) = justify_line(node.justify, room, used, gap_x, end - first, false);
            for position in first..end {
                let child_node = self.node(plan[position].index).ok_or(Full { needed: 0 })?;
                let margins = child_node.style.margin;
                let across = sizes[position].1;
                let align = child_node.style.align_self.unwrap_or(node.align);
                let across_constraint = match child_node.style.height {
                    Size::Points(_) => plan[position].cross,
                    _ => cross(child_node),
                };
                let offset = if across == tallest || matches!(align, Align::Start | Align::Stretch) {
                    margins.top
                } else {
                    align_offset(align, (plan[position].main, across), Axis::Row, tallest, 0., 0.) + margins.top
                };
                self.place(
                    plan[position].index,
                    Constraint::Fixed(plan[position].main),
                    across_constraint,
                    rect.x + padding.left + cursor + margins.left,
                    rect.y + padding.top + top + offset,
                    children_clip,
                    scratch,
                )?;
                cursor += sizes[position].0 + gap;
            }
            first = end;
            top += tallest + gap_y;
        }
        Ok((rect.w, rect.h))
    }

    /// The size a child asks for across the main axis of its stack.
    ///
    /// `fixed` is the size the caller fixed for the stack across that axis,
    /// inside its padding, and `limit` is the most the stack may take there.
    /// Either is `None` when the caller does not say.
    ///
    /// A child that names its own size gets it. A child that asks for all the
    /// room gets it, fixed or only limited. A child that is stretched gets the
    /// full width or height of the stack when the stack's own size there is
    /// fixed; under a limit it may take less, as any other child does, and its
    /// text still wraps at the limit. A child that fits its content is never
    /// stretched to the stack.
    fn cross_offers(stack: &Node<'p>, fixed: Option<f32>, limit: Option<f32>) -> impl FnMut(&Node<'_>) -> Constraint {
        // Siblings in one stack or wrapped line share the available room.
        // Reuse the last offer before applying each child's own limits.
        let mut last = None;
        move |child| {
            let style = &child.style;
            let (own, margins, min, max) = match stack.axis {
                Axis::Row => (style.height, style.margin.vertical(), style.min_height, style.max_height),
                Axis::Column => (style.width, style.margin.horizontal(), style.min_width, style.max_width),
            };
            let stretch = style.align_self.unwrap_or(stack.align) == Align::Stretch;
            let key = (size_kind(own), size_bits(own), stretch, margins.to_bits());
            let offer = match last {
                Some((prior, offer)) if prior == key => offer,
                _ => {
                    let offer = Self::offer(own, stretch, fixed, limit, margins);
                    last = Some((key, offer));
                    offer
                }
            };
            match offer {
                Constraint::Fixed(value) => Constraint::Fixed(clamp(value, min, max)),
                other => other,
            }
        }
    }

    fn offer(own: Size, stretch: bool, fixed: Option<f32>, limit: Option<f32>, margins: f32) -> Constraint {
        #[cfg(test)]
        OFFERS.set(OFFERS.get() + 1);
        if let Some((kind, bits)) = inuit_inaug::cross_of(size_kind(own), size_bits(own), stretch, fixed, limit, margins) {
            return constraint_from_words(kind, bits);
        }
        let room = |value: f32| Constraint::Fixed((value - margins).max(0.0));
        let most = |value: f32| Constraint::AtMost((value - margins).max(0.0));
        match own {
            Size::Points(size) => Constraint::Fixed(size),
            Size::Fill => fixed.or(limit).map_or(Constraint::Content, room),
            Size::Fit => limit.map_or(Constraint::Content, most),
            Size::Auto if !stretch => limit.map_or(Constraint::Content, most),
            Size::Auto => match fixed {
                Some(size) => room(size),
                None => limit.map_or(Constraint::Content, most),
            },
        }
    }

    fn place_scroll(&mut self, index: u32, content: f32, room: f32, request: f32) -> f32 {
        let (offset, limit) = inuit_inaug::scroll_bounds_of(content, room, request).unwrap_or_else(|| {
            let limit = (content - room).max(0.);
            (clamp(request, 0., limit), limit)
        });
        if let Some(entry) = self.nodes.get_mut(index as usize) {
            entry.scroll = offset;
            entry.scroll_max = limit;
        }
        offset
    }

    // A negative margin can pull the cursor back past an earlier edge. Use
    // placed boxes so the visible edge includes final gaps and alignment,
    // without increasing the wrapper's flow size or moving its next sibling.
    fn overlap_end(&self, node: &Node<'_>, axis: Axis) -> f32 {
        let mut direct = f32::NEG_INFINITY;
        let mut nested = f32::NEG_INFINITY;
        let mut overlap = false;
        for i in node.children() {
            let Some(child) = self.node(i) else { continue };
            let Some(laid) = self.nodes.get(i as usize) else { continue };
            let m = child.style.margin;
            let (before, after, end) = match axis {
                Axis::Row => (m.left, m.right, laid.rect.right()),
                Axis::Column => (m.top, m.bottom, laid.rect.bottom()),
            };
            overlap |= before < 0. || after < 0.;
            direct = direct.max(end + after.max(0.));
            // A nested viewport or an explicit clip owns its own overflow.
            if !child.style.clip && child.child_count != 0 {
                nested = nested.max(self.overlap_end(child, axis));
            }
        }
        if overlap { direct.max(nested) } else { nested }
    }

    fn include_overlaps(&mut self, index: usize, node: &Node<'_>) {
        let Some(port) = self.nodes.get(index) else { return };
        let end = self.overlap_end(node, node.axis);
        if end == f32::NEG_INFINITY { return; }
        let pad = inset(&node.style);
        let (start, room) = match node.axis {
            Axis::Row => (port.rect.x + pad.left, port.rect.w - pad.horizontal()),
            Axis::Column => (port.rect.y + pad.top, port.rect.h - pad.vertical()),
        };
        let room = room.max(0.);
        let (old, clip) = (port.scroll, port.clip);
        let extent = end - start + old;
        if extent <= room + port.scroll_max { return; }
        let delta = old - self.place_scroll(index as u32, extent, room, node.scroll);
        if delta == 0. { return; }
        let shift = if node.axis == Axis::Row { (delta, 0.) } else { (0., delta) };
        for i in node.children() {
            if let Some(entry) = self.memo.get_mut(i as usize) {
                entry.offset.0 += shift.0;
                entry.offset.1 += shift.1;
            }
            self.shift_scrolled(i, shift, clip);
        }
    }

    fn shift_scrolled(&mut self, index: u32, (dx, dy): (f32, f32), clip: Option<Rect>) {
        let Some(node) = self.node(index) else { return };
        let Some(laid) = self.nodes.get_mut(index as usize) else { return };
        if let Some(entry) = self.memo.get_mut(index as usize) {
            entry.reused = false;
            if let Some(placement) = &mut entry.placement { placement.2 = clip; }
        }
        laid.rect.x += dx;
        laid.rect.y += dy;
        if laid.text.is_some() {
            laid.text_origin.0 += dx;
            laid.text_origin.1 += dy;
        }
        if let Some(caret) = &mut laid.caret {
            caret.x += dx;
            caret.anchor_x += dx;
            caret.top += dy;
            caret.bottom += dy;
            caret.marked = caret.marked.map(|(from, to)| (from + dx, to + dx));
        }
        let clip = if node.style.clip { clipped_through(clip, laid.rect) } else { clip };
        laid.clip = clip;
        for child in node.children() {
            self.shift_scrolled(child, (dx, dy), clip);
        }
    }

    /// Lays out a stack and everything inside it.
    // Share temporaries with place instead of retaining two frames per level.
    #[cfg_attr(target_os = "none", inline(always))]
    fn stack(
        &mut self,
        node: &Node<'p>,
        index: u32,
        width: Option<f32>,
        height: Option<f32>,
        limit_width: Option<f32>,
        limit_height: Option<f32>,
        x: f32,
        y: f32,
        clip: Option<Rect>,
        scratch: &mut Scratch<'a>,
    ) -> Result<(f32, f32), Full> {
        let style = &node.style;
        let padding = inset(style);
        let axis = node.axis;
        let row = axis == Axis::Row;
        let spacing = stack_gaps_through(&node, self.screen.scale);
        let main_gap = along_through(spacing, axis);
        let scrollable = matches!(node.kind, Kind::Scroll | Kind::List);
        let center_overflow = row && !scrollable && !style.wrap && node.justify == Justify::Center
            && node.classes.iter().any(|c| c.str() == Some(CENTER_OVERFLOW));
        // Clamped outer bounds and inner room along each axis. `stack_w` and
        // `stack_h` are `None` when the caller only limited the stack or left
        // it to its content.
        let (width, limit_width, inner_w, stack_w) =
            stack_bounds(width, limit_width, style.min_width, style.max_width, padding.horizontal());
        let (height, _, inner_h, stack_h) =
            stack_bounds(height, limit_height, style.min_height, style.max_height, padding.vertical());
        if style.overlay {
            let rect = final_box(style, x, y, width.or(fixed_through(style.width)).unwrap_or(0.),
                height.or(fixed_through(style.height)).unwrap_or(0.));
            let (w, h) = (rect.w, rect.h);
            if self.measuring { return Ok((w, h)); }
            let clip = if style.clip { clipped_through(clip, rect) } else { clip };
            let room_w = Some(w - padding.horizontal());
            let room_h = Some(h - padding.vertical());
            for i in node.children() {
                let Some(child) = self.node(i) else { continue };
                let margin = child.style.margin;
                self.place(i,
                    Self::offer(child.style.width, false, None, room_w, margin.horizontal()),
                    Self::offer(child.style.height, false, None, room_h, margin.vertical()),
                    x + padding.left + margin.left, y + padding.top + margin.top, clip, scratch)?;
            }
            return Ok((w, h));
        }
        if let Some(template) = grid::template(node) {
            return self.grid(node, index, template, (stack_w, stack_h), (inner_w, inner_h),
                spacing, x, y, clip, scratch);
        }
        // A minimum can widen the offered line. In a horizontal scroller the
        // row's own maximum may be the only limit at which to wrap.
        let inner_w = if row && style.wrap && !scrollable && width.is_none() {
            let inset = padding.horizontal();
            inuit_inaug::wrap_room_of(limit_width, style.min_width, style.max_width, inset).unwrap_or_else(|| {
                limit_width.or_else(|| style.max_width.is_finite().then_some(style.max_width))
                    .map(|w| (w.max(style.min_width) - inset).max(0.).abs())
            })
        } else { inner_w };
        let (inner_main, inner_cross) = if row { (inner_w, inner_h) } else { (inner_h, inner_w) };
        let (stack_main, stack_cross) = if row { (stack_w, stack_h) } else { (stack_h, stack_w) };
        // A wrapping row stretches children within their line, whose height
        // is unknown until after measuring the children at their natural size.
        let wrapping = row && style.wrap && !scrollable && inner_main.is_some();
        let child_cross = if wrapping { None } else { stack_cross };
        let children = node.children();
        let count = children.len();
        if count == 0 && wrapping && let Some(room) = inner_main {
            return self.wrapped(node, spacing, index, &[], &[], room, inner_cross, (width, height), x, y, clip, scratch);
        }
        // A wrapper is measured repeatedly. Keep its one child's temporary
        // plan in this frame instead of leaving each pass in the arena.
        let empty = Child { index: 0, main: 0.0, cross: Constraint::Content };
        let mut single = ([empty], [(0.0, 0.0)]);
        // A fixed child height makes its width probe independent of the row's
        // height. Even an auto width gets the same offer at the same room.
        let mut many = None;
        let (plan, sizes) = if count == 1 {
            (&mut single.0[..], &mut single.1[..])
        } else if let Some(prior) = &self.fixed_row && prior.index == index && inner_main == Some(prior.room) {
            // Copy instead of zero-filling the usual two loans so the caller's
            // arena and the first failing allocation stay identical.
            let plan = scratch.put_slice(prior.plan)?;
            let sizes = scratch.put_slice(prior.sizes)?;
            return self.wrapped(node, spacing, index, plan, sizes, prior.room, inner_cross, (width, height), x, y, clip, scratch);
        } else {
            let (plan, sizes) = many.insert((scratch.filled(count, empty)?, scratch.filled(count, (0.0f32, 0.0f32))?));
            (&mut plan[..], &mut sizes[..])
        };
        let shrink = !scrollable && !(row && style.wrap) && inner_main.is_some()
            && children.clone().any(|i| self.node(i).is_some_and(|n| n.style.flex_shrink > 0.0));

        // First pass: the size each child starts with along the main axis.
        // A child that keeps the size of its content is measured before a
        // child that grows, wherever each of them stands. What grows then
        // fills the room the others leave, as `flex-1` does beside a button
        // that names no size, instead of taking the room that button needs.
        let screen = self.screen;
        let pass = |grows| {
            children.clone().filter_map(move |i| {
                let child = screen.node(i)?;
                ((child.style.flex_grow > 0.0) == grows).then_some((i, child))
            })
        };
        let mut used = 0.0f32;
        // Even finite factors can overflow an f32 sum or underflow when
        // multiplied by fractional spare room. Round only the final share.
        let mut growing = 0.0f64;
        let mut capped = false;
        let definite = stack_main.is_some() && !scrollable && !(row && style.wrap);
        let mut zero_basis = false;
        // True when a child could not fit in the room that was left for it
        // without breaking a word, so the row continues on a new line for it.
        let mut continues = false;
        let mut cross_offer = Self::cross_offers(node, child_cross, inner_cross);
        for (child_index, child) in pass(false).chain(pass(true)) {
            let position = (child_index - children.start) as usize;
            let cross = cross_offer(child);
            let margins = child.style.margin;
            let around = if row { margins.horizontal() } else { margins.vertical() };
            let zero = definite && child.style.flex_basis_zero && child.style.flex_grow > 0.0;
            let fixed_main = if zero {
                // An explicit minimum replaces the automatic floor, even at zero.
                let s = &child.style;
                if row { s.explicit_min_width.then_some(s.min_width.max(inset(s).horizontal())) }
                else { s.explicit_min_height.then_some(s.min_height.max(inset(s).vertical())) }
            } else { fixed_main_of(child, axis) }.map(|size| match axis {
                Axis::Row => clamp(size, child.style.min_width, child.style.max_width),
                Axis::Column => clamp(size, child.style.min_height, child.style.max_height),
            });
            let main = match fixed_main {
                Some(size) => size,
                None => {
                    // A scrolling row measures full widths instead of wrapping
                    // text to what remains of the viewport. So does a row that
                    // wraps: a child that has no room on its line moves whole
                    // to the next one, so it is measured against a whole line
                    // and keeps its own width and height there.
                    // A row that centers overflow measures auto text at its natural width.
                    let intrinsic = center_overflow && child.kind == Kind::Text && child.style.width == Size::Auto;
                    let cap_scroll = !row && matches!(child.kind, Kind::Scroll | Kind::List);
                    let needs_room = row || child.style.height == Size::Fill || cap_scroll;
                    let left = inner_main.filter(|_| needs_room && !scrollable && !intrinsic && !zero).map(|room| {
                        // Measure siblings against the same width before dividing
                        // a shortage. Otherwise the last text pays for it all.
                        let fills = child.style.width == Size::Fill || (child.style.flex_grow > 0.0 && child.kind != Kind::Text);
                        let wrap = row && node.style.wrap;
                        let shrink = row && shrink;
                        #[cfg(test)]
                        ROOM_PROBES.set(ROOM_PROBES.get() + 1);
                        inuit_inaug::child_room_of(room, used, main_gap, count, around, wrap, shrink, fills).unwrap_or_else(|| {
                            if wrap { (room - around).max(0.) }
                            else if shrink && !fills { room }
                            else { (room - used - main_gap * gaps(count)).max(0.0) }
                        })
                    });
                    let limit = left.map_or(Constraint::Content, Constraint::AtMost);
                    let (width, height) = match axis {
                        Axis::Row => (limit, cross),
                        Axis::Column if child.style.height == Size::Fill => (cross, limit),
                        Axis::Column => (cross, Constraint::Content),
                    };
                    let mut size = self.measure(child_index, width, height, scratch)?;
                    // A text whose longest word does not fit in the room that is
                    // left is not broken to fit there. It is measured against the
                    // whole row instead, and the row continues on a new line for it,
                    // as a row that wraps does.
                    if row && !node.style.wrap && child.kind == Kind::Text && child.style.line_clamp == 0
                        && left.is_some_and(|room| self.longest_word(child_index) + inset(&child.style).horizontal() > room + 0.01)
                    {
                        let whole = inner_main.map_or(Constraint::Content, Constraint::AtMost);
                        size = self.measure(child_index, whole, cross, scratch)?;
                        continues = true;
                    }
                    let main = if wrapping { size.0 } else { along_through(size, axis) };
                    // A box that scrolls is no taller than the room that is left
                    // in the column, and scrolls what does not fit.
                    if cap_scroll {
                        left.map_or(main, |left| main.min(left))
                    } else {
                        main
                    }
                }
            };
            zero_basis |= zero;
            // A specified size caps the automatic minimum, not the final share.
            let main = if zero && fixed_main.is_none() {
                let content = if row { self.min_content_width(child_index).unwrap_or(main) } else { main };
                fixed_main_of(child, axis).map_or(content, |size| size.min(content))
            } else { main };
            let grow = if child.style.flex_grow > 0.0 { child.style.flex_grow } else { 0.0 };
            if grow > 0.0 {
                let max = if row { child.style.max_width } else { child.style.max_height };
                capped |= max.is_finite();
            }
            if let Some(slot) = plan.get_mut(position) {
                *slot = Child { index: child_index, main, cross };
            }
            used += main + around;
            growing += f64::from(grow);
        }
        // A screen with one view in it gives the view the whole screen, unless
        // the view names its own size.
        if node.role == Role::Screen && count == 1 && !zero_basis {
            if let Some(only) = plan.first_mut() {
                if self.node(only.index).is_some_and(|child| fixed_main_of(child, axis).is_none()) {
                    if let Some(room) = inner_main {
                        // The view takes the room, so none of it is left to
                        // share out among children that grow.
                        used += room - only.main;
                        only.main = room;
                    }
                }
            }
        }
        // A lone child has no gaps. If it fits and cannot grow, it is done.
        if let Some(room) = inner_main.filter(|&room| growing > 0.0 || (shrink && (count > 1 || used > room))) {
            let left = inuit_inaug::stack_balance_of(room, used, main_gap, count)
                .unwrap_or_else(|| room - used - main_gap * gaps(count));
            if left > 0.0 && zero_basis {
                self.share_room(plan, row, left, scratch)?;
            } else if left > 0.0 && capped {
                // Borrow the second pass's storage. Neither margins nor gaps
                // participate in the distribution.
                for (child, slot) in plan.iter().zip(sizes.iter_mut()) {
                    let Some(n) = self.node(child.index) else { continue };
                    let max = if row { n.style.max_width } else { n.style.max_height };
                    *slot = (max.max(child.main), n.style.flex_grow.max(0.0));
                }
                if distribute(scratch, &mut self.flex, plan, sizes, left).is_none() {
                    grow_children(plan, sizes, left);
                }
            } else if left > 0.0 && growing > 0.0 {
                let fraction = f64::from(left) / growing;
                for child in plan.iter_mut() {
                    if let Some(n) = self.node(child.index).filter(|n| n.style.flex_grow > 0.0) {
                        child.main += (fraction * f64::from(n.style.flex_grow)) as f32;
                    }
                }
            } else if left < -0.01 && shrink {
                // Borrow the second pass's storage for the minimum and
                // shrink factor. Padding and gaps cannot give up space.
                for (item, slot) in plan.iter().zip(sizes.iter_mut()) {
                    let Some(child) = self.node(item.index) else { continue };
                    let s = &child.style;
                    let basis = if row { s.width } else { s.height };
                    if (zero_basis && s.flex_basis_zero && s.flex_grow > 0.0) || s.flex_shrink == 0.0 || item.main == 0.0 || basis == Size::Fit {
                        continue;
                    }
                    let mut min = if row {
                        s.min_width.max(inset(s).horizontal())
                    } else {
                        s.min_height.max(inset(s).vertical())
                    };
                    if child.kind == Kind::Text && !s.clip {
                        if row && s.line_clamp == 0 {
                            if fixed_through(s.width).is_some() {
                                self.measure(item.index, Constraint::Fixed(item.main), Constraint::Content, scratch)?;
                            }
                            min = min.max(self.longest_word(item.index) + inset(s).horizontal());
                        } else if !row {
                            min = min.max(self.measure(item.index, item.cross, Constraint::Content, scratch)?.1);
                        }
                    }
                    if min < item.main {
                        *slot = (min, s.flex_shrink);
                    }
                }
                let deficit = distribute(scratch, &mut self.flex, plan, sizes, left)
                    .unwrap_or_else(|| shrink_children(plan, sizes, -left));
                continues = !zero_basis && row && deficit > 0.01 && plan.iter().any(|item| self.node(item.index).is_some_and(|n| n.kind == Kind::Text));
            }
        }

        // Second pass: each child's full size under its final constraints.
        let wrap_room = inner_main.filter(|_| row && !scrollable && (style.wrap || continues));
        let mut fixed_heights = true;
        let mut used = 0.0f32;
        let mut cross_content = 0.0f32;
        let main_edges = |m: Edges| if row { (m.left, m.right) } else { (m.top, m.bottom) };
        for (position, child) in plan.iter_mut().enumerate() {
            let Some(child_node) = self.node(child.index) else { continue };
            let cross = child.cross;
            let main = Constraint::Fixed(child.main);
            let size = match cross {
                Constraint::Fixed(across) => match axis {
                    Axis::Row => (child.main, across),
                    Axis::Column => (across, child.main),
                },
                _ if wrap_room.is_some() => self.measure(child.index, main, cross, scratch)?,
                _ => self.measure(child.index, width_through(axis, main, cross), height_through(axis, main, cross), scratch)?,
            };
            let margins = child_node.style.margin;
            if wrap_room.is_some() {
                fixed_heights &= matches!(child_node.style.height, Size::Points(_));
                // Keep the actual child width for placement. Both the line
                // planner and the cursor need its outer size, including margins.
                child.main = size.0;
                sizes[position] = (size.0 + margins.horizontal(), size.1 + margins.vertical());
                continue;
            }
            sizes[position] = size;
            let main_margins = if row { margins.horizontal() } else { margins.vertical() };
            used = inuit_inaug::main_extent_of(size, row, main_margins, used)
                .unwrap_or_else(|| extent_value(used + (along(size, axis) + main_margins)));
            let across_margins = if row { margins.vertical() } else { margins.horizontal() };
            cross_content = inuit_inaug::cross_extent_of(size, row, across_margins, cross_content).unwrap_or_else(|| {
                let outer = across(size, axis) + across_margins;
                if outer > cross_content { outer } else { cross_content }
            });
        }
        // A row that has no room continues on a second line: one that is told
        // to wrap, and one where a word would otherwise have to be broken.
        if let Some(room) = wrap_room {
            let size = self.wrapped(node, spacing, index, plan, sizes, room, inner_cross, (width, height), x, y, clip, scratch)?;
            // Capped growth may borrow additional scratch during distribution.
            if style.wrap && self.measuring && fixed_heights && !capped && count > 1
                && let Some((plan, sizes)) = many {
                self.fixed_row = Some(FixedRow { index, room, plan, sizes });
            }
            return Ok(size);
        }
        let content_main = stack_extent(used, main_gap, count);
        // A stack takes the size the caller fixed for it, or else the size of
        // its content. Only a stack that asks for all the room fills a size it
        // was merely limited to: a button beside another is as wide as its
        // label and its padding, and fills its container when the template
        // says so.
        let main = sized_through(if row { style.width } else { style.height }, stack_main, inner_main, content_main);
        let cross = sized_through(if row { style.height } else { style.width }, stack_cross, inner_cross, cross_content);
        let (w, h) = if row {
            (main + padding.horizontal(), cross + padding.vertical())
        } else {
            (cross + padding.horizontal(), main + padding.vertical())
        };
        // A size the caller fixed is kept, even when the content needs more,
        // unless the node asks for the size of its content.
        let outer = |own, fixed: Option<f32>, padded| {
            inuit_inaug::outer_of(own == Size::Fit, fixed, padded)
                .unwrap_or_else(|| fixed.filter(|_| own != Size::Fit).unwrap_or(padded))
        };
        let (w, h) = (outer(style.width, width, w), outer(style.height, height, h));
        let rect = final_box(style, x, y, w, h);
        let main = if scrollable {
            let room = if row { rect.w - padding.horizontal() } else { rect.h - padding.vertical() };
            room.max(0.0)
        } else {
            main
        };
        // A measurement asks for the size of the stack only. Its children were
        // each measured at their final size in the second pass, so the third
        // pass would lay them out again at a position that is thrown away.
        if self.measuring {
            return Ok((rect.w, rect.h));
        }
        let children_clip =
            if style.clip { clipped_through(clip, rect) } else { clip };
        if !style.clip
            && (inner_main.is_some_and(|room| overflows(content_main, room))
                || inner_cross.is_some_and(|room| overflows(cross_content, room)))
        {
            self.warn(index, WarningKind::Overflows, scratch)?;
        }

        // Third pass: each child is laid out at its final size and position.
        if let Some(entry) = self.memo.get_mut(index as usize) {
            entry.replay = Replay::Stack;
        }
        let (mut cursor, gap) = justify_line(node.justify, main, used, main_gap, count, center_overflow);
        if scrollable {
            cursor -= self.place_scroll(index, content_main, main, node.scroll);
        }
        for (position, child) in plan.iter().enumerate() {
            let Some(child_node) = self.node(child.index) else { continue };
            let size = sizes[position];
            let margins = child_node.style.margin;
            let (before, after) = main_edges(margins);
            let (above, below) = if row { (margins.top, margins.bottom) } else { (margins.left, margins.right) };
            let align = child_node.style.align_self.unwrap_or(node.align);
            let offered = child.cross;
            let cross_offset = align_offset(align, size, axis, cross, above, below);
            let main_offset = cursor + before;
            let (dx, dy) = if row { (main_offset, cross_offset) } else { (cross_offset, main_offset) };
            if let Some(entry) = self.memo.get_mut(child.index as usize) {
                entry.offset = (dx, dy);
            }
            self.place(
                child.index,
                width_through(axis, Constraint::Fixed(child.main), offered),
                height_through(axis, Constraint::Fixed(child.main), offered),
                rect.x + padding.left + dx,
                rect.y + padding.top + dy,
                children_clip,
                scratch,
            )?;
            cursor = inuit_inaug::advance_of(size, row, before, after, gap, cursor)
                .unwrap_or_else(|| extent_value(cursor + (along(size, axis) + before + after + gap)));
        }
        Ok((rect.w, rect.h))
    }
}

/// The name of the role of a node, for a tree printout.
/// The clip of a node that cuts off its content: the part of the clip around
/// it that lies inside the node's rectangle. A clip that does not meet the
/// rectangle is empty and not absent, so nothing of the content is drawn.
/// An absent clip means that nothing confines the node.
pub fn clipped(clip: Option<inuit_core::math::Rect>, rect: inuit_core::math::Rect) -> Option<inuit_core::math::Rect> {
    Some(clip.map_or(rect, |outer| {
        outer.intersect(rect).unwrap_or(inuit_core::math::Rect { x: outer.x, y: outer.y, w: 0.0, h: 0.0 })
    }))
}

// The functions above stay as they are, as the measure of the parts written in
// Inauguration. The layout calls the functions below, which go through
// Inauguration when the build has linked `inaug/layout/layout.in` and through the
// Rust otherwise.

/// The kind of a size, as `inaug/layout/layout.in` reads it: 0 for one the content
/// decides, 1 for a number of points, 2 for all the room and 3 for the size of
/// the content.
fn size_kind(size: Size) -> usize {
    match size {
        Size::Auto => 0,
        Size::Points(_) => 1,
        Size::Fill => 2,
        Size::Fit => 3,
    }
}

/// The bits of a size when it is a number of points, and 0 for any other size.
fn size_bits(size: Size) -> usize {
    match size {
        Size::Points(value) => value.to_bits() as usize,
        _ => 0,
    }
}

/// A constraint as `inaug/layout/layout.in` reads it: its kind and its bits. The kind
/// is 0 for a size the caller fixed, 1 for the most the caller lets a node
/// take and 2 for the size of the content.
fn constraint_words(value: Constraint) -> (usize, usize) {
    match value {
        Constraint::Fixed(value) => (0, value.to_bits() as usize),
        Constraint::AtMost(value) => (1, value.to_bits() as usize),
        Constraint::Content => (2, 0),
    }
}

/// A constraint from its kind and its bits.
fn constraint_from_words(kind: usize, bits: usize) -> Constraint {
    match kind {
        1 => Constraint::AtMost(f32::from_bits(bits as u32)),
        2 => Constraint::Content,
        _ => Constraint::Fixed(f32::from_bits(bits as u32)),
    }
}

/// The bits of a length as a word.
fn word(value: f32) -> usize {
    value.to_bits() as usize
}

/// The length a word holds.
fn length(word: usize) -> f32 {
    f32::from_bits(word as u32)
}

/// The four lengths of a rectangle as words.
fn words(rect: inuit_core::math::Rect) -> [usize; 4] {
    [rect.x, rect.y, rect.w, rect.h].map(word)
}

/// The axis as `inaug/layout/layout.in` reads it: 0 for a column and 1 for a row.
fn axis_number(axis: Axis) -> usize {
    usize::from(axis == Axis::Row)
}

/// The size of a node that the caller fixed, through Inauguration when the
/// build has linked `inaug/layout/layout.in` and through the Rust otherwise.
fn fixed_through(size: Size) -> Option<f32> {
    let Some(inaug) = inuit_inaug::layout() else {
        return fixed(size);
    };
    inaug
        .fixed_of(size_kind(size), size_bits(size))
        .map(length)
        .or_else(|| fixed(size))
}

/// The size of a node along one axis, through Inauguration when the build has
/// linked `inaug/layout/layout.in` and through the Rust otherwise.
fn sized_through(own: Size, fixed: Option<f32>, limit: Option<f32>, content: f32) -> f32 {
    let Some(inaug) = inuit_inaug::layout() else {
        return sized(own, fixed, limit, content);
    };
    length(inaug.sized_of(
        size_kind(own),
        size_bits(own),
        fixed.map(word),
        limit.map(word),
        word(content),
    ))
}

/// The first of two sizes in a row and the second in a column, through
/// Inauguration when the build has linked `inaug/layout/layout.in` and through the
/// Rust otherwise.
fn along_through(size: (f32, f32), axis: Axis) -> f32 {
    let Some(inaug) = inuit_inaug::layout() else {
        return along(size, axis);
    };
    length(inaug.along_of(word(size.0), word(size.1), axis_number(axis)))
}

/// The constraint on the width from those on the main axis and on the other,
/// through Inauguration when the build has linked `inaug/layout/layout.in` and
/// through the Rust otherwise.
fn width_through(axis: Axis, main: Constraint, cross: Constraint) -> Constraint {
    let Some(inaug) = inuit_inaug::layout() else {
        return width_of(axis, main, cross);
    };
    let (main_kind, main_bits) = constraint_words(main);
    let (cross_kind, cross_bits) = constraint_words(cross);
    inaug
        .width_of_words(
            axis_number(axis),
            main_kind,
            main_bits,
            cross_kind,
            cross_bits,
        )
        .map(|(kind, bits)| constraint_from_words(kind, bits))
        .unwrap_or_else(|| width_of(axis, main, cross))
}

/// The constraint on the height from those on the main axis and on the other,
/// through Inauguration when the build has linked `inaug/layout/layout.in` and
/// through the Rust otherwise.
fn height_through(axis: Axis, main: Constraint, cross: Constraint) -> Constraint {
    let Some(inaug) = inuit_inaug::layout() else {
        return height_of(axis, main, cross);
    };
    let (main_kind, main_bits) = constraint_words(main);
    let (cross_kind, cross_bits) = constraint_words(cross);
    inaug
        .height_of_words(
            axis_number(axis),
            main_kind,
            main_bits,
            cross_kind,
            cross_bits,
        )
        .map(|(kind, bits)| constraint_from_words(kind, bits))
        .unwrap_or_else(|| height_of(axis, main, cross))
}

/// The limit of a constraint, through Inauguration when the build has linked
/// `inaug/layout/layout.in` and through the Rust otherwise.
fn limit_through(value: Constraint) -> Option<f32> {
    let Some(inaug) = inuit_inaug::layout() else {
        return limit_of(value);
    };
    let (kind, bits) = constraint_words(value);
    inaug
        .limit_of_bits(kind, bits)
        .map(length)
        .or_else(|| limit_of(value))
}

fn overflows(content: f32, room: f32) -> bool {
    inuit_inaug::overflows_of(content, room).unwrap_or_else(|| content > room + 0.5)
}

fn align_offset(align: Align, size: (f32, f32), axis: Axis, room: f32, near: f32, far: f32) -> f32 {
    let mode = match align { Align::Stretch | Align::Start => 0, Align::Center => 1, Align::End => 2 };
    inuit_inaug::align_of(size, axis == Axis::Row, room, near, far, mode).unwrap_or_else(|| match align {
        Align::Stretch | Align::Start => near,
        Align::Center => (room - across(size, axis) - near - far) / 2.0 + near,
        Align::End => room - across(size, axis) - far,
    })
}

fn justify_line(justify: Justify, room: f32, used: f32, gap: f32, count: usize, center_overflow: bool) -> (f32, f32) {
    let mode = match justify {
        Justify::Center if center_overflow => 4,
        Justify::Start => 0, Justify::Center => 1, Justify::End => 2, Justify::Between => 3,
    };
    inuit_inaug::justify_of(room, used, gap, count, mode).unwrap_or_else(|| {
        let free = room - used - gap * gaps(count);
        let spare = if center_overflow { free } else { free.max(0.) };
        match justify {
            Justify::Center => (spare / 2., gap),
            Justify::End => (spare, gap),
            Justify::Between if count > 1 => (0., ((room - used) / gaps(count)).max(gap)),
            _ => (0., gap),
        }
    })
}

fn extent_value(total: f32) -> f32 {
    if total.is_nan() { f32::NAN } else { total }
}

fn stack_extent(used: f32, gap: f32, count: usize) -> f32 {
    inuit_inaug::stack_extent_of(used, gap, count).unwrap_or_else(|| extent_value(used + gap * gaps(count)))
}

/// How many gaps lie between `count` children, through Inauguration when the
/// build has linked `inaug/layout/layout.in` and through the Rust otherwise.
fn gaps_through(count: usize) -> f32 {
    if count <= 1 { return 0.0; }
    let Some(inaug) = inuit_inaug::layout() else {
        return gaps(count);
    };
    length(inaug.gaps_of(count))
}

/// The clip of a node inside its rectangle, through Inauguration when the
/// build has linked `inaug/layout/layout.in` and through the Rust otherwise.
fn clipped_through(
    clip: Option<inuit_core::math::Rect>,
    rect: inuit_core::math::Rect,
) -> Option<inuit_core::math::Rect> {
    let Some(inaug) = inuit_inaug::layout() else {
        return clipped(clip, rect);
    };
    inaug
        .clipped_of(clip.map(words), words(rect))
        .map(|out| inuit_core::math::Rect {
            x: length(out[0]),
            y: length(out[1]),
            w: length(out[2]),
            h: length(out[3]),
        })
        .or_else(|| clipped(clip, rect))
}

/// The gaps across and along the main axis of a stack, through Inauguration
/// when the build has linked `inaug/layout/style.in` and through the Rust otherwise.
/// Only gap declarations need to cross the binding. Keep the large loan off
/// the common path and read oversized class lists directly as before.
fn stack_gaps_through(node: &Node<'_>, scale: f32) -> (f32, f32) {
    let Some(inaug) = inuit_inaug::style() else {
        return stack_gaps(node, scale);
    };
    match node.classes.len() {
        0 => (node.spacing, node.spacing),
        1..=4 => lend_gaps::<4>(inaug, node, scale),
        5..=48 => lend_gaps::<48>(inaug, node, scale),
        _ => stack_gaps(node, scale),
    }
}

#[inline(never)]
fn lend_gaps<const MOST: usize>(inaug: &inuit_inaug::Style, node: &Node<'_>, scale: f32) -> (f32, f32) {
    let mut classes = [""; MOST];
    let mut count = 0;
    for class in node.classes {
        let Some(text) = class.str().filter(|name| name.starts_with("gap-")) else { continue };
        classes[count] = text;
        count += 1;
    }
    if count == 0 {
        return (node.spacing, node.spacing);
    }
    inaug
        .stack_gaps_of(&classes[..count], node.spacing, scale)
        .unwrap_or_else(|| stack_gaps(node, scale))
}

pub fn role_name(role: Role) -> &'static str {
    match role {
        Role::Screen => "screen",
        Role::Group => "group",
        Role::Text => "text",
        Role::Button => "button",
        Role::List => "list",
        Role::ListItem => "listitem",
        Role::Input => "input",
        Role::Image => "image",
    }
}
