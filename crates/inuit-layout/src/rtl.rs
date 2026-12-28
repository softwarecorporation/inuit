//! Direction for inline labels and plain fields. Fields keep one
//! visual cell per grapheme so a selection can cut through a number.

use inuit_core::{edit::grapheme_boundary, scratch::{Full, Scratch, ScratchVec}, tree::Node};
use inuit_text::{Cell, Face, Placed, TextLayout};

#[derive(PartialEq, Eq)]
pub(super) enum FieldRun { Simple, Mixed, Composed, Attached, SingleMark, Controls, Unsupported }

pub(super) fn invisible(ch: char) -> bool {
    matches!(ch, '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}')
}

pub(super) fn transparent(ch: char) -> bool {
    matches!(ch, '\u{200b}' | '\u{200d}' | '\u{200e}' | '\u{2060}' | '\u{feff}')
}

pub(super) fn field_mark(ch: char) -> bool {
    matches!(ch, '\u{300}'..='\u{36f}' | '\u{591}'..='\u{5bd}' | '\u{5bf}' | '\u{5c1}' | '\u{5c2}'
        | '\u{5c4}' | '\u{5c5}' | '\u{5c7}')
}

// Layout and hit testing must agree on the alphabet handled by Levels.
pub(super) fn field_run(text: &str, face: Option<&Face<'_>>) -> FieldRun {
    let (mut latin_or_separator, mut hebrew) = (false, false);
    let mut previous = ' ';
    let mut composed = false;
    let mut attached = false;
    let mut stacked = false;
    let mut controls = false;
    let mut double = false;
    for (at, ch) in text.char_indices() {
        match ch {
            ' ' | '0'..='9' => (),
            '\t' => controls = true,
            _ if invisible(ch) => {
                // A strong letter or paragraph edge fixes the adjacent level.
                let next = text[at + ch.len_utf8()..].chars().next();
                let letter = |c: char| c.is_ascii_alphabetic() || matches!(c, 'א'..='ת');
                if invisible(previous) {
                    if let Some(c) = next && !letter(c) {
                        if !hebrew || attached || composed || at + ch.len_utf8() + c.len_utf8() != text.len()
                            || inuit_text::has_latin_pair(text) { return FieldRun::Unsupported; }
                        let preceding = if transparent(ch) { text[..at].chars().rev().find(|&c| !transparent(c)) } else { None };
                        return if inuit_text::terminal_expansion_supported(face, preceding, c) { FieldRun::Controls }
                            else { FieldRun::Unsupported };
                    }
                    double = true;
                } else if (at != 0 && !letter(previous) && !field_mark(previous))
                    || !next.is_none_or(|c| letter(c) || invisible(c)) {
                    return FieldRun::Unsupported;
                }
                controls = true;
            }
            ',' | '.' | '+' | '-' | '$' | '%' | '#' | '₪' | '€' | '£' | '−' | 'a'..='z' | 'A'..='Z'
                | 'À'..='Ö' | 'Ø'..='ö' | 'ø'..='ÿ' | '\u{fb00}'..='\u{fb06}' => latin_or_separator = true,
            'א'..='ת' => hebrew = true,
            // Layout checks the actual font. Hit testing already has its cells.
            '\u{300}'..='\u{36f}' if previous.is_ascii_alphabetic()
                && face.map_or_else(|| inuit_text::latin_pair(previous, ch), |f| f.composed_pair(previous, ch)).is_some() => composed = true,
            _ if field_mark(ch) && previous.is_ascii_alphabetic() => attached = true,
            '\u{300}'..='\u{36f}' if matches!(previous, '\u{300}'..='\u{36f}') => {
                attached = true;
                stacked = true;
            }
            _ => return FieldRun::Unsupported,
        }
        previous = ch;
    }
    let supported = |face: &Face<'_>| text.chars().filter(|&ch| field_mark(ch)).all(|ch| face.field_mark_supported(ch));
    if controls {
        if !hebrew || !latin_or_separator || stacked { return FieldRun::Unsupported; }
        if attached || composed {
            for (at, mark) in text.char_indices().filter(|&(_, ch)| field_mark(ch)) {
                let mut before = text[..at].chars().rev();
                let Some(base) = before.next() else { return FieldRun::Unsupported };
                let previous = before.next();
                let after = &text[at + mark.len_utf8()..];
                if double && (!after.is_empty() || !before.clone().next().is_some_and(invisible)) {
                    return FieldRun::Unsupported;
                }
                if previous.is_none_or(|c| matches!(c, 'א'..='ת')) && after.starts_with(invisible) { continue; }
                if !after.is_empty() || !previous.is_some_and(invisible) { return FieldRun::Unsupported; }
                let mut letters = before.filter(|&c| !transparent(c));
                if double || (mark == '\u{305}' && face.is_some_and(|f| f.glyph(mark) != 0)) {
                    let preceding = previous.filter(|&c| transparent(c)).and_then(|_| letters.clone().next());
                    if !inuit_text::terminal_pair_supported(face, preceding, base, mark) { return FieldRun::Unsupported; }
                } else if !inuit_text::field_pair_supported(face, base, mark) { return FieldRun::Unsupported; }
                let Some(face) = face else { continue };
                // A transparent control can leave this base inside a pair or
                // triple. Replay has no mark anchor for a ligature component.
                if !previous.is_some_and(transparent) || (base == 'j' && !double) { continue; }
                let Some(second) = letters.next() else { continue };
                let mut join = inuit_text::latin_ligatures(face);
                let pair = join(second, base, None).is_some();
                if pair
                    || letters.next().is_some_and(|first| matches!(join(first, second, Some(base)), Some((_, 3)))) {
                    // A triple alone did not pass the pair's attachment checks.
                    if double && pair && matches!((base, mark), ('j', '\u{323}') | ('i', '\u{305}')) { continue; }
                    // An intact composition has already passed the ligature
                    // check with its actual glyph. For example, f + í is not fi.
                    if double && inuit_text::terminal_pair_glyph(face, base, mark).is_some() { continue; }
                    return FieldRun::Unsupported;
                }
            }
            if attached && !face.is_none_or(supported) { return FieldRun::Unsupported; }
        }
        return FieldRun::Controls;
    }
    if attached {
        if !hebrew { return FieldRun::Unsupported; }
        let Some(face) = face else { return FieldRun::Attached };
        if Levels::marked_label(face, text) { return FieldRun::Attached; }
        // A single mark can travel with its Latin base without reordering
        // the cluster or reconstructing stacked mark positions.
        if !stacked && supported(face) {
            return FieldRun::SingleMark;
        }
        return FieldRun::Unsupported;
    }
    if latin_or_separator && hebrew { FieldRun::Mixed }
    else if composed { FieldRun::Composed }
    else { FieldRun::Simple }
}

pub(super) use inuit_text::Levels;

#[test]
fn trailing_field_marks_keep_missing_accents_but_exclude_canonical_replacements() {
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let face = Face::new(font, 0, 400).unwrap();
    for reader in [Some(&face), None] {
        for text in ["אa\u{200d}À\u{300}", "אa\u{200d}ב\u{5b0}", "אa\u{200d}q\u{340}",
            "אf\u{301}\u{200d}\u{200b}i", "אa\u{200d}\u{200b}q\u{344}", "אa\u{200d}\u{200b}a\u{300}\u{301}",
            "אa\u{301}\u{200b}\u{200d}i\u{301}"] {
            assert!(field_run(text, reader) == FieldRun::Unsupported, "{text:?}");
        }
        assert!(field_run("אff\u{200b}\u{200e}i\u{301}", reader) == FieldRun::Controls);
        assert!(field_run("אa\u{200d}q\u{300}", reader) == FieldRun::Controls);
        assert!(field_run("אa\u{200d}q\u{305}", reader) == FieldRun::Controls);
        assert!(field_run("אa\u{200d}\u{200b}q\u{305}", reader) == FieldRun::Controls);
        assert!(field_run("אa\u{200d}\u{200b}a\u{300}", reader) == FieldRun::Controls);
    }
    let attached = "אa\u{200d}\u{200b}q\u{300}";
    let regular = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    assert!(field_run(attached, Some(&face)) == FieldRun::Controls);
    assert!(field_run("אa\u{200d}\u{200b}q\u{5b0}", Some(&face)) == FieldRun::Controls);
    assert!(field_run(attached, Some(&regular)) == FieldRun::Controls);
    assert!(field_run(attached, None) == FieldRun::Controls);
    assert!(field_run("אf\u{200d}\u{200b}i\u{301}", Some(&face)) == FieldRun::Controls);
    assert!(field_run("אf\u{200d}\u{200b}i\u{305}", Some(&face)) == FieldRun::Controls);
    assert!(field_run("אf\u{200d}i\u{305}", Some(&face)) == FieldRun::Unsupported);
    assert!(field_run("אf\u{200c}\u{200b}i\u{301}", Some(&face)) == FieldRun::Controls);
}

// A compact cell can cover many glyphs. Reuse the output pens for raw
// advances, and keep the extent of positive steps if tracking retreats.
fn place_span(ink: &mut [Placed], cell: &mut Cell, x: &mut f32, tracking: f32, last_gap: f32) {
    let reverse = cell.level == 1;
    let mut low = f32::INFINITY;
    let mut high = f32::NEG_INFINITY;
    for j in 0..ink.len() {
        let k = if reverse { ink.len() - 1 - j } else { j };
        let before = *x;
        let gap = if k + 1 == ink.len() { last_gap } else { tracking };
        if reverse { *x += gap; }
        let advance = ink[k].x;
        ink[k].x = *x;
        *x += advance;
        if !reverse { *x += gap; }
        if *x > before { low = low.min(before); high = high.max(*x); }
    }
    (cell.left, cell.right) = if low < high { (low, high) } else { (*x, *x) };
}

// The host adds each glyph and gap in visual order. Mirroring rounded
// logical pens can put the shared edge one representable float too far.
pub(super) fn visual_rows(face: &Face<'_>, node: &Node<'_>, laid: &mut TextLayout<'_>, cells: &mut [Cell], ink: &mut [Placed], rtl: bool, marked: bool) {
    let mut first = 0;
    let mut widest = 0f32;
    let height = laid.height / laid.lines.max(1) as f32;
    let blank = |c: &Cell| matches!(node.text.as_bytes().get(c.start), Some(b' ' | b'\t'));
    for row in cells.chunk_by_mut(|a, b| a.top == b.top) {
        let end = row[row.len() - 1].glyph_end;
        let count = row.len() - usize::from(row[row.len() - 1].start == node.text.len());
        let (line, suffix) = row.split_at_mut(count);
        let mut trailing = 0.;
        for i in (0..count).rev().take_while(|&i| blank(&line[i])) {
            trailing += line[i].left + if i == 0 { 0. } else { node.inline[line[i - 1].span].letter_spacing };
        }
        let mut x = 0.;
        // Level zero reads forward. Walk each embedded group backwards,
        // keeping its level-two Latin and numeric runs in reading order.
        let mut group = 0;
        while group < count {
            let mut stop = group + 1;
            while stop < count && (line[stop].level == 0) == (line[group].level == 0) { stop += 1; }
            let mut right = stop;
            while right > group {
                let mut left = right - 1;
                let reverse = line[left].level == 1;
                while !reverse && left > group && line[left - 1].level == line[left].level { left -= 1; }
                for i in left..right {
                    let start = if i == 0 { first } else { line[i - 1].glyph_end };
                    let c = &mut line[i];
                    let style = &node.inline[c.span];
                    let gap = if i + 1 < count || !suffix.is_empty() { style.letter_spacing } else { 0. };
                    if !marked {
                        place_span(&mut ink[start..c.glyph_end], c, &mut x, style.letter_spacing, gap);
                        continue;
                    }
                    let advance = c.left;
                    c.left = x;
                    if blank(c) { x += advance + gap; } else {
                        if reverse { x += gap; }
                        let pen = x;
                        for k in start..c.glyph_end {
                            ink[k].x = pen + (laid.glyphs[k].x - laid.glyphs[start].x);
                            if k == start { x += advance; }
                            else if ink[k].glyph == 0 { x += face.inline_advance(Some(style), 0) * style.font_size; }
                        }
                        if !reverse { x += gap; }
                    }
                    c.right = x;
                }
                right = left;
            }
            group = stop;
        }
        let mut width = x - trailing;
        if let Some(marker) = suffix.first_mut() {
            let start = line.last().map_or(first, |c| c.glyph_end);
            let size = marker.right;
            // An empty line has no directional run to align.
            if count != 0 {
                for g in &mut ink[start..end] { g.x -= size; }
                marker.left = -size;
                marker.right = 0.;
            }
            width += size;
        }
        widest = widest.max(width);
        if rtl { row[0].bottom = x; }
        first = end;
    }
    laid.width = widest;
    if rtl { align_rows(node, cells, ink, widest, height, 0); }
}

// The first cell lends its bottom edge to the row pen until we know the
// widest row. A marker alone has no directional run to align.
fn align_rows(node: &Node<'_>, cells: &mut [Cell], ink: &mut [Placed], widest: f32, height: f32, mut first: usize) {
    for row in cells.chunk_by_mut(|a, b| a.top == b.top) {
        let shift = if row[0].start == node.text.len() { 0. } else { widest - row[0].bottom };
        row[0].bottom = row[0].top + height;
        let end = row[row.len() - 1].glyph_end;
        if let Some(glyphs) = ink.get_mut(first..end) { for g in glyphs { g.x += shift; } }
        for c in row { c.left += shift; c.right += shift; }
        first = end;
    }
}

// Trailing spaces are selectable to the left of an RTL line's origin.
fn rtl_origin(node: &Node<'_>, space: f32) -> f32 {
    if let Some(x) = inuit_inaug::rtl_origin_of(node.text, space, node.style.letter_spacing) { return x; }
    -node.text.bytes().rev().take_while(|b| matches!(b, b' ' | b'\t'))
        .map(|b| space * if b == b'\t' { 4. } else { 1. } + node.style.letter_spacing).sum::<f32>()
}

pub(super) fn terminal_composition(face: &Face<'_>, text: &str) -> Option<(usize, u16)> {
    let mut tail = text.char_indices().rev();
    let (_, mark @ '\u{300}'..='\u{36f}') = tail.next()? else { return None };
    let (at, base) = tail.next()?;
    if !invisible(tail.next()?.1) || !invisible(tail.next()?.1) { return None; }
    Some((at, inuit_text::terminal_pair_glyph(face, base, mark)?))
}

// A newly admitted split needs its mark positioned from the visual pen.
// Keep the cached placement for static splits already handled by plain shaping.
fn replay_mark(face: &Face<'_>, text: &str, start: usize) -> bool {
    let base = text.as_bytes()[start];
    if !base.is_ascii_alphabetic() || text[..start].chars().rev().take_while(|&ch| invisible(ch)).count() != 2 { return false; }
    if face.is_variable() { return true; }
    let Some(mark) = text[start + 1..].chars().next() else { return false };
    // When ff wins over ffi the missing overline still advances from i.
    if mark == '\u{305}' && face.glyph(mark) == 0 { return true; }
    let Some(pair) = inuit_text::canonical_latin_pair(base as char, mark) else { return false };
    inuit_text::latin_pair(base as char, mark).is_none() || face.glyph(pair) == 0
}

fn field_order(cells: &mut [Cell]) {
    // Reverse nested level-2 runs first so the enclosing RTL reversal
    // restores the reading order of digits and Latin ligatures.
    if inuit_inaug::field_order_of(cells).is_none() {
        for group in cells.chunk_by_mut(|a, b| (a.level == 0) == (b.level == 0)) {
            if group[0].level == 0 { continue; }
            for run in group.chunk_by_mut(|a, b| a.level == b.level) {
                if run[0].level == 2 { run.reverse(); }
            }
            group.reverse();
        }
    }
}

// Measurement folds repeated Hebrew joiners but reserves a slot per scalar.
// Spread row limits backwards so the next unread cell stays intact. Never
// borrow more storage if the measured ranges do not partition the text.
fn spread_limits(text: &str, cells: &mut ScratchVec<'_, Cell>, count: usize) -> Option<()> {
    let len = cells.len();
    let first = *cells.as_slice().first()?;
    let mut no_growth = Scratch::new(&mut []);
    for _ in len..count { cells.push(&mut no_growth, first).ok()?; }
    let mut end = count;
    let mut limit = text.len();
    for i in (0..len).rev() {
        let cell = *cells.as_slice().get(i)?;
        if cell.end != limit || cell.start >= limit { return None; }
        let start = end.checked_sub(text.get(cell.start..limit)?.chars().count())?;
        if start < i { return None; }
        cells.as_mut_slice().get_mut(start..end)?.fill(cell);
        end = start;
        limit = cell.start;
    }
    (end == 0 && limit == 0).then_some(())
}

pub(super) struct MixedRows {
    rtl: bool,
    punctuation: bool,
    latin_joiners: bool,
    hebrew_joiners: bool,
    compositions: usize,
}

impl MixedRows {
    pub(super) fn new(text: &str, rtl: bool, spacing: f32) -> Option<Self> {
        let mut rows = Self { rtl, punctuation: false, latin_joiners: false, hebrew_joiners: false, compositions: 0 };
        for part in text.split_inclusive('\n') {
            if Levels::simple_rows(part) {
                rows.latin_joiners |= part.ends_with("\u{200d}\n");
            } else if part.bytes().all(|b| matches!(b, b' '..=b'~' | b'\n')) {
                rows.punctuation = true;
            } else {
                let base = part.strip_suffix("\u{200d}\n")?.trim_end_matches('\u{200d}');
                // A single Latin pair can occupy one measured slot. Check the
                // actual font before consuming the mark in the row walk.
                let mut pair = base.chars();
                if let (Some(letter), Some(mark), None) = (pair.next(), pair.next(), pair.next())
                    && inuit_text::latin_pair(letter, mark).is_some() {
                    rows.compositions += 1;
                    rows.latin_joiners = true;
                    continue;
                }
                if !base.ends_with(|c| matches!(c, 'א'..='ת')) || !inuit_text::starts_right(base)
                    || !Levels::simple_label(base) { return None; }
                rows.hebrew_joiners = true;
            }
        }
        if rows.compositions != 0 && !rows.hebrew_joiners { return None; }
        // Only the Hebrew-only path reorders individual joiner slots.
        if rows.hebrew_joiners && !rows.latin_joiners && (!rtl || spacing != 0.) { return None; }
        Some(rows)
    }
}

// Resolve direction across the paragraph, but reorder only within a measured
// row. Explicit breaks delimit paragraphs even when a row has no ink.
pub(super) fn mixed_rows<'a>(face: &Face<'_>, node: &Node<'_>, laid: &mut TextLayout<'a>, runs: MixedRows,
    retained: bool, room: f32, scratch: &mut Scratch<'a>) -> Result<&'a [Cell], Full> {
    let text = node.text;
    let blank = |at: usize| matches!(text.as_bytes().get(at), Some(b' ' | b'\t'));
    let no_ink = |p: &str| p.bytes().all(|b| matches!(b, b' ' | b'\t'));
    let rows = || laid.glyphs.chunk_by(|a, b| a.baseline == b.baseline);
    let visible = rows().count();
    // When both paragraphs have joiners, reorder whole clusters so the
    // invisible glyphs cannot acquire a tracking interval of their own.
    let fold_first = runs.latin_joiners;
    let fold_rtl = runs.hebrew_joiners && !fold_first;
    let tracked = node.style.letter_spacing != 0.;
    let flags = runs.rtl as usize | (tracked as usize) << 1 | (fold_first as usize) << 2
        | (runs.hebrew_joiners as usize) << 3 | (runs.punctuation as usize) << 4;
    let facts = inuit_inaug::field_paragraphs_of(text, [laid.glyphs.len(), runs.compositions, visible, laid.lines as usize], flags);
    let (count, slots, ligatures, space_row, need_ends) = if let Some(p) = &facts {
        if p.plan == 0 { return Ok(&[]); }
        (p.count, p.slots, p.plan & 4 != 0, p.plan & 8 != 0, p.plan & 2 != 0)
    } else {
        let count = laid.glyphs.len() + text.bytes().filter(|b| matches!(b, b' ' | b'\t' | b'\n')).count();
        let missing = visible + text.split('\n').filter(|p| no_ink(p)).count() != laid.lines as usize;
        let slots = text.chars().count() - runs.compositions;
        let separate = || !runs.rtl && !tracked && text.contains('\n')
            && text.split('\n').all(|p| p.is_ascii() || p.chars().all(|c| matches!(c, 'א'..='ת')));
        if runs.punctuation && (count != slots || text.contains('\t') || !separate()) { return Ok(&[]); }
        let ligatures = runs.compositions == 0 && count < slots && ((fold_first && runs.hebrew_joiners) || separate());
        let space_row = missing && !fold_first && !text.contains('\t') && !(fold_rtl && text.contains("  "));
        if (count != slots && !ligatures) || (missing && !fold_first && tracked)
            || (space_row && !ligatures && !separate()) { return Ok(&[]); }
        (count, slots, ligatures, space_row, ligatures || runs.punctuation || missing)
    };
    // Retained Hebrew ink is already visual. Only Latin paragraphs may share glyphs.
    if ligatures && fold_first && runs.hebrew_joiners
        && text.split('\n').any(|p| p.as_bytes().contains(&0xd7) && inuit_text::has_latin_pair(p)) { return Ok(&[]); }
    // An expansion and a ligature can cancel in the glyph count.
    if text.chars().any(|ch| face.expanded_accent(ch).is_some()) || laid.glyphs.iter().any(|g| g.fallback != 0) {
        return Ok(&[]);
    }
    let style = &node.style;
    let styled = face.varied(style.font_weight, style.axes);
    let face = styled.as_ref().unwrap_or(face);
    let plain = ligatures && !fold_first;
    if plain {
        // The measured Latin glyphs stay in logical order even on restore.
        // Check the font's substitutions (including fj and ffj) before
        // borrowing scratch. A Hebrew paragraph only contributes its length.
        let mut ink = laid.glyphs.iter();
        let mut join = inuit_text::latin_ligatures(face);
        let mut kerned_space = false;
        let mut other_neighbors = false;
        let mut pair_tail = false;
        for part in text.split('\n') {
            if !part.is_ascii() {
                if ink.nth(part.chars().count() - 1).is_none() { return Ok(&[]); }
                continue;
            }
            let mut chars = part.chars();
            let mut previous = None;
            while let Some(ch) = chars.next() {
                if ch == '\t' { previous = None; continue; }
                let mut look = chars.clone();
                let (id, len) = if let Some((id, len)) = look.next().and_then(|next| join(ch, next, look.next())) {
                    chars.nth(usize::from(len - 2));
                    (id, len)
                } else { (face.glyph(ch), 1) };
                if ch != ' ' && (id == 0 || ink.next().map(|g| g.glyph) != Some(id)) { return Ok(&[]); }
                if let Some((left, space, pair)) = previous {
                    if space || ch == ' ' { kerned_space |= face.kerning(left, id) != 0.; }
                    else if pair && ch.is_ascii_alphabetic() && let &[first, second, _] = part.as_bytes() {
                        // A prior pair can hide a competing triple such as fft.
                        // Check this paragraph with an empty cache.
                        if space_row && inuit_text::latin_ligatures(face)(first as char, second as char, Some(ch))
                            != Some((left, 2)) { return Ok(&[]); }
                        pair_tail = true;
                    } else { other_neighbors = true; }
                }
                previous = Some((id, ch == ' ', len == 2));
            }
        }
        if ink.next().is_some() { return Ok(&[]); }
        // Latin ink was checked above, so a missing glyph is a Hebrew slot.
        // In a three-letter paragraph a verified pair leaves just one letter:
        // no second substitution can compete for the remaining slot.
        let supported = if space_row {
            // The pair and its tail fill their paragraph, so the wrapped
            // space belongs to another paragraph with its own measured ends.
            kerned_space && !other_neighbors
        } else if laid.glyphs.iter().any(|g| g.glyph == 0) {
            // With no separators or neighbours, each nonempty Latin
            // paragraph is one verified cluster. All Hebrew slots use
            // the same missing-glyph advance, including on restore.
            !other_neighbors && (kerned_space || pair_tail || (facts.as_ref().map_or_else(|| !text.contains([' ', '\t']), |p| p.blanks == 0)
                && text.chars().filter(|c| !c.is_ascii()).all(|c| face.glyph(c) == 0)))
        } else {
            !kerned_space || !(other_neighbors || pair_tail)
        };
        if !supported { return Ok(&[]); }
    }
    if runs.hebrew_joiners {
        let id = face.glyph('\u{200d}');
        if id == 0 || face.advance(id) != 0. { return Ok(&[]); }
    }
    let line = style.line_height.unwrap_or(face.line_height() * style.font_size);
    let space = face.advance(face.glyph(' ')) * style.font_size;
    // A baseline cannot tell which of two adjacent blanks wrapped, even
    // when both lines have ink. Read the measured ends before reordering.
    let measured = need_ends || (facts.is_none() && laid.lines as usize > text.split('\n').count()
        && text.as_bytes().windows(2).any(|pair| matches!(pair, [b' ' | b'\t', b' ' | b'\t'])));
    let mut cells = if measured {
        inuit_text::plain_cell_buffer(face, text, style, line, room, scratch)?
    } else { ScratchVec::with_capacity(scratch, count)? };
    if measured && fold_rtl && cells.len() < count && spread_limits(text, &mut cells, count).is_none() {
        return Ok(&[]);
    }
    // A restored snapshot has visual ink already. Only its stops were dropped.
    let mut ink = ScratchVec::with_capacity(scratch, if retained { 0 } else { laid.glyphs.len() })?;
    let mut glyph_end = 0;
    let mut attached = 0;
    let mut widest = 0f32;
    let mut rows = rows();
    let mut paragraphs = text.split('\n');
    let Some(mut paragraph) = paragraphs.next() else { return Ok(&[]) };
    let mut blank_row = no_ink(paragraph);
    let mut base = 0;
    let mut right = runs.rtl;
    let mut levels = Levels::new(paragraph, right);
    let mut chars = paragraph.char_indices().peekable();
    let mut cursor = 0;
    let mut measured_start = 0;
    for i in 0..laid.lines {
        let top = i as f32 * line;
        let first = cursor;
        let mut source = measured_start;
        let (glyphs, limit) = if measured {
            let Some(rest) = cells.as_slice().get(measured_start..) else { return Ok(&[]) };
            // A folded output cell may consume several measured slots.
            let last = rest.iter().take_while(|c| c.top == top).inspect(|_| measured_start += 1).last();
            let stop = last.map_or(glyph_end, |c| c.glyph_end);
            let Some(row) = laid.glyphs.get(glyph_end..stop) else { return Ok(&[]) };
            (row, last.map_or(text.len(), |c| c.end))
        } else if blank_row {
            (&[][..], text.len())
        } else {
            let Some(row) = rows.next() else { return Ok(&[]) };
            (row, text.len())
        };
        let mut index = 0;
        while let Some((at, ch)) = chars.next_if(|&(at, _)| base + at < limit && (index < glyphs.len() || blank(base + at))) {
            let start = base + at;
            source += 1;
            if fold_first && ch == '\u{200d}' {
                let Some([.., base]) = cells.as_mut_slice().get_mut(first..cursor) else { return Ok(&[]) };
                base.end = start + ch.len_utf8();
                attached += 1;
                index += 1;
                continue;
            }
            let (level, hebrew) = if ch == '\u{200d}' { (1, true) } else { levels.inline_at(at, paragraph.len()) };
            let mut end = start + ch.len_utf8();
            let ch = if runs.compositions != 0 && let Some((_, mark)) = chars.next_if(|&(_, c)| matches!(c, '\u{300}'..='\u{36f}')) {
                let Some(pair) = face.composed_pair(ch, mark) else { return Ok(&[]) };
                if face.expanded_accent(pair).is_some() { return Ok(&[]); }
                end += mark.len_utf8();
                pair
            } else { ch };
            // Measured letters sharing an ink slot belong to one ligature.
            // Each terminal joiner takes a glyph slot even when measurement
            // folds it into the last letter's cell.
            let shared = ligatures && ch.is_ascii_alphabetic() && source < measured_start
                && chars.peek().is_some_and(|(_, next)| next.is_ascii_alphabetic())
                && cells.as_slice().get(source).is_some_and(|c| text.get(c.start..c.end)
                    .is_some_and(|part| c.glyph_end == glyph_end + index + part.chars().count()));
            let latin = (plain || space_row || runs.punctuation) && !right;
            let advance = if shared { 0. } else if ch == '\t' { 4. * space } else if ch == ' ' && !latin { space } else {
                let id = if ch != ' ' && ligatures && cursor > first && cells.as_slice().get(cursor - 1).is_some_and(|c| c.glyph_end > index) {
                    let Some(glyph) = glyphs.get(index) else { return Ok(&[]) };
                    glyph.glyph
                } else { face.glyph(ch) };
                index += usize::from(ch != ' ');
                let mut width = face.advance(id) * style.font_size;
                // A space has no ink slot. Keep its pair only on the measured row.
                if id != 0 && let Some(&(at, next)) = chars.peek() && next != '\t'
                    && let Some(other) = (if next == ' ' { (latin && base + at < limit).then(|| face.glyph(' ')) }
                        else { glyphs.get(index).map(|g| if latin { g.glyph } else { face.glyph(next) }) })
                    && other != 0 && let kern = face.kerning(id, other) && kern != 0.
                    && levels.clone().inline_at(at, paragraph.len()) == (level, hebrew) && (!hebrew || face.hebrew_kerning()) {
                    width += kern * style.font_size;
                }
                width
            };
            let cell = Cell { start, end, level, top, bottom: top + line,
                left: 0., right: advance, span: 0, glyph_end: index + usize::from(shared) };
            if measured {
                let Some(slot) = cells.as_mut_slice().get_mut(cursor) else { return Ok(&[]) };
                *slot = cell;
            } else { cells.push(scratch, cell)?; }
            cursor += 1;
        }
        let end = base + chars.peek().map_or(paragraph.len(), |p| p.0);
        let newline = chars.peek().is_none() && end < limit;
        if newline {
            let cell = Cell { start: end, end: end + 1, level: u8::from(right), top, bottom: top + line,
                left: 0., right: 0., span: 0, glyph_end: index };
            if measured {
                let Some(slot) = cells.as_mut_slice().get_mut(cursor) else { return Ok(&[]) };
                *slot = cell;
            } else { cells.push(scratch, cell)?; }
            cursor += 1;
        }
        let Some(row) = cells.as_mut_slice().get_mut(first..cursor) else { return Ok(&[]) };
        // Trailing blanks follow the base direction for ordering only. Keep
        // their resolved levels for selection and insertion stops.
        let mut split = row.len() - usize::from(newline);
        let mut trailing = 0.;
        for c in row.iter().rev().skip(usize::from(newline)).take_while(|c| blank(c.start)) {
            split -= 1;
            trailing += c.right + if c.start == base { 0. } else { style.letter_spacing };
        }
        let (content, rest) = row.split_at_mut(split);
        field_order(content);
        if right { rest.reverse(); row.rotate_left(split); }
        let mut x = 0.;
        let letter = |c: &Cell| text.as_bytes().get(c.start).is_some_and(u8::is_ascii_alphabetic);
        for cluster in row.chunk_by_mut(|a, b| ligatures && a.glyph_end == b.glyph_end && letter(a) && letter(b)) {
            let origin = x;
            let Some(c) = cluster.last_mut() else { return Ok(&[]) };
            let gap = if c.end >= end { 0. } else { style.letter_spacing };
            let advance = c.right;
            c.left = x;
            c.right = x + (advance + gap);
            if c.start == end || blank(c.start) { x = c.right; } else {
                if c.level == 1 { x += gap; }
                if !retained {
                    let Some(glyph) = glyphs.get(c.glyph_end - 1) else { return Ok(&[]) };
                    ink.push(scratch, Placed { x, ..*glyph })?;
                }
                glyph_end += 1;
                x += advance;
                if c.level != 1 { x += gap; }
            }
            for (i, _) in text[c.start..c.end].chars().skip(1).filter(|&ch| ch == '\u{200d}').enumerate() {
                if !retained {
                    let Some(glyph) = glyphs.get(c.glyph_end + i) else { return Ok(&[]) };
                    ink.push(scratch, Placed { x, ..*glyph })?;
                }
                glyph_end += 1;
            }
            c.glyph_end = glyph_end;
            if cluster.len() > 1 {
                let width = if plain { advance } else { x - origin };
                let letters = cluster.len() as f32;
                for (i, letter) in cluster.iter_mut().enumerate() {
                    letter.left = origin + width * i as f32 / letters;
                    letter.right = origin + width * (i + 1) as f32 / letters;
                    letter.glyph_end = glyph_end;
                }
            }
        }
        widest = widest.max(x - trailing);
        if right && let Some(first) = row.first_mut() { first.bottom = x; }
        if newline {
            base = end + 1;
            let Some(next) = paragraphs.next() else { return Ok(&[]) };
            paragraph = next;
            blank_row = no_ink(paragraph);
            right = inuit_text::starts_right(paragraph);
            levels = Levels::new(paragraph, right);
            chars = paragraph.char_indices().peekable();
        }
    }
    if cursor + attached != slots || glyph_end != laid.glyphs.len() { return Ok(&[]); }
    let mut first = 0;
    let mut start = 0;
    for part in text.split_inclusive('\n') {
        let end = first + part.chars().filter(|&c| !fold_first || !matches!(c, '\u{200d}' | '\u{300}'..='\u{36f}')).count();
        let Some(group) = cells.as_mut_slice().get_mut(first..end) else { return Ok(&[]) };
        if inuit_text::starts_right(part) {
            align_rows(node, group, ink.as_mut_slice(), widest, line, start);
        }
        let Some(last) = group.last() else { return Ok(&[]) };
        start = last.glyph_end;
        first = end;
    }
    // In visual order the terminal joiners precede their Hebrew base. Keep
    // the measured glyph slots but expose only the cluster's insertion stop.
    if fold_rtl {
        cursor = 0;
        let mut end = None;
        for i in 0..cells.len() {
            let Some(mut cell) = cells.as_slice().get(i).copied() else { return Ok(&[]) };
            let Some(cluster) = text.get(cell.start..cell.end) else { return Ok(&[]) };
            if cluster == "\u{200d}" {
                end.get_or_insert(cell.end);
                continue;
            }
            if let Some(limit) = end.take() { cell.end = limit; }
            let Some(slot) = cells.as_mut_slice().get_mut(cursor) else { return Ok(&[]) };
            *slot = cell;
            cursor += 1;
        }
    }
    let Some(visible) = cells.into_slice().get(..cursor) else { return Ok(&[]) };
    laid.width = widest;
    if !retained { laid.glyphs = ink.into_slice(); }
    Ok(visible)
}

pub(super) fn reorder<'a>(node: &Node<'_>, laid: &mut TextLayout<'a>, cells: &mut [Cell], face: &Face<'_>,
    mut joined: impl FnMut(usize) -> Option<(usize, u16)>, composition: Option<(usize, u16)>, scratch: &mut Scratch<'a>) -> Result<(), Full> {
    let text = node.text.as_bytes();
    let base = u8::from(inuit_text::starts_right(node.text));
    field_order(cells);

    let mut ink = ScratchVec::with_capacity(scratch, laid.glyphs.len())?;
    let px = node.style.font_size;
    let mut x = if base == 1 { rtl_origin(node, face.advance(face.glyph(' ')) * px) } else { 0. };
    let mut visual = x;
    // Divide a ligature or a control plus ZWJ at its visual origin. Adding
    // rounded shares separately can move a midpoint click across a stop.
    for cluster in cells.chunk_by_mut(|a, b| a.glyph_end == b.glyph_end && a.span == b.span
        && (a.span < a.glyph_end || node.text[a.start.max(b.start)..].starts_with('\u{200d}'))) {
        let c = cluster[0];
        let count = cluster.len();
        let width = c.right;
        let mut next = visual + width;
        if c.span < c.glyph_end {
            let source = &laid.glyphs[c.span..c.glyph_end];
            let mut pen = visual;
            let rtl = c.level == 1;
            let end = if rtl { c.end } else { cluster[count - 1].end };
            let gap = if end < text.len() { node.style.letter_spacing } else { 0. };
            if rtl { pen += gap; }
            next = pen + c.left;
            if !rtl { next += gap; }
            let substitution = if count > 1 { joined(c.start) } else { None };
            for (i, mut glyph) in source.iter().copied().enumerate() {
                // The substitution can span more than one source grapheme.
                if let Some((_, id)) = substitution {
                    glyph.glyph = id;
                } else if let Some((at, id)) = composition && at == c.start {
                    glyph.glyph = id;
                }
                if i == 1 && c.end == text.len() && node.text[c.start..].ends_with('\u{305}')
                    && node.text[..c.start].ends_with(invisible)
                    && let Some(id) = face.field_overline(source[0].glyph, glyph.glyph) {
                    glyph.glyph = id;
                    glyph.x = pen + face.advance(source[0].glyph) * px;
                    glyph.baseline = source[0].baseline;
                } else if i == 1 && source.len() == 2 && c.end == text.len() && replay_mark(face, node.text, c.start) {
                    glyph.x = face.field_mark_x(source[0].glyph, glyph.glyph, pen, px);
                    // The missing mark advances ink separately, but insertion
                    // stops use the sum of both advances as one cluster.
                    if glyph.glyph == 0 { next = glyph.x + face.advance(0) * px; }
                } else {
                    glyph.x = pen + (glyph.x - source[0].x);
                }
                ink.push(scratch, glyph)?;
                if i == 0 && substitution.is_some_and(|(limit, _)| limit == text.len())
                    && let Some(mark @ ('\u{323}' | '\u{305}')) = node.text.chars().next_back() {
                    glyph.x = pen + face.advance(glyph.glyph) * px;
                    glyph.glyph = face.glyph(mark);
                    if glyph.glyph == 0 { next = glyph.x + face.advance(0) * px; }
                    ink.push(scratch, glyph)?;
                }
            }
        }
        visual = next;
        let mut left = x;
        for (i, cell) in cluster.iter_mut().enumerate() {
            cell.span = 0;
            cell.glyph_end = ink.len();
            cell.left = left;
            left = if i + 1 == count { x + width } else { x + width * (i + 1) as f32 / count as f32 };
            cell.right = left;
        }
        x = left;
    }
    // Host ink aligns to the nonnegative line width. Insertion stops
    // keep the signed pen even when negative tracking reverses the line.
    if base == 1 {
        laid.width = visual.max(0.);
        if visual < 0. { for g in ink.as_mut_slice() { g.x -= visual; } }
    }
    laid.glyphs = ink.into_slice();
    Ok(())
}

// Hebrew needs no joining. Also allow an isolated RTL letter, but leave
// mixed scripts and explicit embeddings to the ordinary plain path.
pub(super) fn simple_cells(text: &str, glyphs: usize) -> Option<usize> {
    if let Some(latin) = text.strip_prefix(['\u{200f}', '\u{61c}']) {
        return (!latin.is_empty() && latin.bytes().all(|b| b.is_ascii_alphanumeric()) && latin.len() == glyphs)
            .then_some(latin.len() + 1);
    }
    let mut hebrew = false;
    let mut isolated = false;
    let mut attached = false;
    let mut ink = 0;
    let mut cells = 0;
    for ch in text.chars() {
        if ch != ' ' { ink += 1; }
        match ch {
            ' ' | '0'..='9' => attached = false,
            'א'..='ת' if !isolated => { hebrew = true; attached = true; }
            _ if attached && field_mark(ch) => continue,
            _ if !hebrew && !isolated && ch.is_alphabetic() => isolated = true,
            _ => return None,
        }
        cells += 1;
    }
    ((hebrew || isolated) && ink == glyphs).then_some(cells)
}

pub(super) fn accent_rows<'a>(face: &Face<'_>, node: &Node<'_>, laid: &mut TextLayout<'a>, logical: &'a [Cell], scratch: &mut Scratch<'a>) -> Result<&'a [Cell], Full> {
    let Some(&tail) = logical.last() else { return Ok(logical) };
    let end = tail.glyph_end;
    if laid.glyphs.iter().any(|g| g.fallback != 0) || end > laid.glyphs.len() { return Ok(logical); }
    // A marker alone has no stop. On a shared row it precedes the text
    // visually and supplies the final insertion point at its left edge.
    let shared = end > 0 && laid.glyphs.get(end).is_some_and(|g| g.baseline == laid.glyphs[end - 1].baseline);
    if shared && laid.glyphs.len() != end + 1 { return Ok(logical); }
    let ink = scratch.put_slice_mut(laid.glyphs)?;
    let cells = scratch.filled(logical.len() + usize::from(shared), tail)?;
    cells[..logical.len()].copy_from_slice(logical);
    let mut first = 0;
    for row in cells[..logical.len()].chunk_by_mut(|a, b| a.top == b.top) {
        let last = row[row.len() - 1];
        let shift = laid.width - last.right;
        let n = row.iter().take_while(|c| node.text[c.start..].starts_with(|ch| matches!(ch, 'א'..='ת'))).count();
        let origin = row.get(n).map_or(last.right, |c| c.left);
        let glyphs = &mut ink[first..last.glyph_end];
        let (hebrew, latin) = row.split_at_mut(n);
        for (i, c) in hebrew.iter_mut().enumerate() {
            (c.left, c.right) = (laid.width - c.right, laid.width - c.left);
            c.level = 1;
            c.glyph_end = last.glyph_end - i;
            glyphs[i].x = c.left + if c.end < last.end || (shared && last.top == tail.top) { node.style.letter_spacing } else { 0. };
        }
        for c in latin {
            c.left += shift - origin;
            c.right += shift - origin;
            c.level = 2;
            c.glyph_end -= n;
        }
        for g in &mut glyphs[n..] { g.x += shift - origin; }
        hebrew.reverse();
        glyphs[..n].reverse();
        row.rotate_left(n);
        glyphs.rotate_left(n);
        first = last.glyph_end;
    }
    if shared {
        let row = cells.partition_point(|c| c.top < tail.top);
        let start = if row == 0 { 0 } else { cells[row - 1].glyph_end };
        let right = laid.width - tail.right;
        let left = right - face.advance(ink[end].glyph) * node.style.font_size;
        ink[end].x = left;
        ink[start..].rotate_right(1);
        cells[row..].rotate_right(1);
        cells[row] = Cell { start: node.text.len(), end: node.text.len(), left, right, level: 1, glyph_end: start + 1, ..tail };
        for cell in &mut cells[row + 1..] { cell.glyph_end += 1; }
    }
    laid.glyphs = ink;
    Ok(cells)
}

// Plain Hebrew letters each occupy two source bytes and one glyph. The
// measured baselines already give us the breaks, even on overwide rows.
// None asks the caller for ordinary cells. An ellipsis alone has Some(&[]).
pub(super) fn hebrew_rows<'a>(face: &Face<'_>, node: &Node<'_>, laid: &mut TextLayout<'a>, scratch: &mut Scratch<'a>) -> Result<Option<&'a [Cell]>, Full> {
    if laid.glyphs.iter().any(|g| g.fallback != 0) { return Ok(None); }
    let style = &node.style;
    let marker = if style.line_clamp == 0 { None } else {
        let id = face.glyph('…');
        let (id, count) = if id == 0 { (face.glyph('.'), 3) } else { (id, 1) };
        if id == 0 { return Ok(None); }
        laid.glyphs.last().filter(|g| g.glyph == id).map(|g| (g.baseline, count))
    };
    let styled = face.varied(style.font_weight, style.axes);
    let face = styled.as_ref().unwrap_or(face);
    let line = style.line_height.unwrap_or(face.line_height() * style.font_size);
    let ink = scratch.put_slice_mut(laid.glyphs)?;
    let mut cells = ScratchVec::with_capacity(scratch, ink.len())?;
    let mut widest = 0f32;
    for (i, row) in ink.chunk_by_mut(|a, b| a.baseline == b.baseline).enumerate() {
        let top = i as f32 * line;
        let count = marker.filter(|m| m.0 == row[0].baseline).map_or(0, |m| m.1);
        if count > row.len() { return Ok(None); }
        let first_letter = cells.len() + count;
        let end = cells.len() + row.len() - count;
        row.reverse();
        let (suffix, letters) = row.split_at_mut(count);
        let mut width = 0.;
        if let Some(first) = suffix.first() {
            let id = first.glyph;
            let advance = face.advance(id) * style.font_size;
            let step = if count == 1 { advance } else { advance + face.kerning(id, id) * style.font_size + style.letter_spacing };
            width = advance + (count - 1) as f32 * step;
            let origin = if letters.is_empty() { 0. } else { -width };
            for (j, glyph) in suffix.iter_mut().enumerate() { glyph.x = origin + j as f32 * step; }
            // An ellipsis alone has no directional run or caret interval.
            if letters.is_empty() {
                widest = widest.max(width);
                break;
            }
            cells.push(scratch, Cell { start: node.text.len(), end: node.text.len(), left: -width, right: 0.,
                top, bottom: top + line, level: 1, glyph_end: cells.len() + count, span: 0 })?;
        }
        let mut x = 0.;
        for (j, glyph) in letters.iter_mut().enumerate() {
            let start = (end - j - 1) * 2;
            let left = x;
            let gap = if j == 0 && count == 0 { 0. } else { style.letter_spacing };
            let advance = face.advance(glyph.glyph) * style.font_size;
            // Host cells add the tracked advance in one step. The glyph
            // pen adds the gap first, which can round differently.
            let right = left + (advance + gap);
            x += gap;
            glyph.x = x;
            x += advance;
            cells.push(scratch, Cell { start, end: start + 2, left, right, top, bottom: top + line,
                level: 1, glyph_end: first_letter + j + 1, span: 0 })?;
        }
        cells.as_mut_slice().last_mut().unwrap().bottom = x;
        widest = widest.max(x + width);
    }
    let mut pen = 0;
    for row in cells.as_mut_slice().chunk_by_mut(|a, b| a.top == b.top) {
        let last = row.last_mut().unwrap();
        let shift = widest - last.bottom;
        last.bottom = last.top + line;
        for glyph in &mut ink[pen..last.glyph_end] { glyph.x += shift; }
        pen = last.glyph_end;
        for cell in row {
            cell.left += shift;
            cell.right += shift;
        }
    }
    laid.width = widest;
    laid.glyphs = ink;
    Ok(Some(cells.into_slice()))
}

pub(super) fn place<'a>(face: &Face<'_>, node: &Node<'_>, laid: &mut TextLayout<'a>, cell_count: usize, scratch: &mut Scratch<'a>) -> Result<&'a [Cell], Full> {
    let text = node.text;
    let style = &node.style;
    let mut cells = ScratchVec::with_capacity(scratch, cell_count)?;
    // A leading right-to-left mark moves after the Latin run. The ink and
    // kerning stay in place; only the run's outer insertion points change.
    if let Some(latin) = text.strip_prefix(['\u{200f}', '\u{61c}']) {
        let offset = text.len() - latin.len();
        let mut left = 0.;
        for i in 0..latin.len() {
            let right = laid.glyphs.get(i + 1).map_or(laid.width, |next| next.x);
            cells.push(scratch, Cell { start: offset + i, end: offset + i + 1, left, right,
                top: 0., bottom: laid.height, level: 2, glyph_end: i + 1, span: 0 })?;
            left = right;
        }
        cells.push(scratch, Cell { start: 0, end: offset, left, right: left, top: 0., bottom: laid.height,
            level: 1, glyph_end: latin.len(), span: 0 })?;
        return Ok(cells.into_slice());
    }
    let styled = face.varied(style.font_weight, style.axes);
    let face = styled.as_ref().unwrap_or(face);
    let space = face.advance(face.glyph(' ')) * style.font_size;
    let mut glyphs = ScratchVec::with_capacity(scratch, laid.glyphs.len())?;
    let mut x = rtl_origin(node, space);
    let mut source = laid.glyphs;
    let mut rest = text;
    let mut word = 0.;
    laid.min_width = 0.;
    while let Some((at, ch)) = rest.char_indices().next_back() {
        let number = ch.is_ascii_digit();
        let start = if number { rest.trim_end_matches(|c: char| c.is_ascii_digit()).len() }
            else { grapheme_boundary(text, at) };
        let end = rest.len();
        let (prefix, part) = rest.split_at(start);
        rest = prefix;
        // Only spaces omit ink in this alphabet. Digits stay in source order.
        let count = if ch == ' ' { 0 } else { part.chars().count() };
        let (before, ink) = source.split_at(source.len() - count);
        source = before;
        for i in 0..if number { count } else { 1 } {
            let start = start + i;
            let end = if number { start + 1 } else { end };
            let gap = if end < text.len() { style.letter_spacing } else { 0. };
            let left = x;
            let cluster = if number { ink.get(i..=i).expect("one glyph per digit") } else { ink };
            if let Some((base, marks)) = cluster.split_first() {
                if !number { x += gap; }
                let first = glyphs.len();
                for &glyph in cluster {
                    glyphs.push(scratch, Placed { x: x + (glyph.x - base.x), ..glyph })?;
                }
                if !marks.is_empty() {
                    let placed = glyphs.as_mut_slice().get_mut(first..).expect("placed cluster");
                    face.position_hebrew(part, placed, style.font_size);
                }
                // Use nominal advances rather than applying Latin pair
                // kerning to a number embedded in the RTL script.
                let advance = face.advance(base.glyph) * style.font_size;
                x += advance;
                word += advance;
                laid.min_width = laid.min_width.max(word);
                word += style.letter_spacing;
                if number { x += gap; }
            } else {
                x += space + gap;
                word = 0.;
            }
            cells.push(scratch, Cell { start, end, left, right: x, top: 0., bottom: laid.height,
                level: if number { 2 } else { 1 }, glyph_end: glyphs.len(), span: 0 })?;
        }
    }
    laid.width = x.max(0.);
    laid.glyphs = glyphs.into_slice();
    Ok(cells.into_slice())
}

// At a run's outer boundaries the paragraph direction wins. Only interior
// stops follow the embedded direction, as in the host's visual_bytes.
pub(super) fn stops(cells: &[Cell]) -> impl Iterator<Item = (&Cell, f32)> {
    let ltr = cells.first().is_some_and(|c| c.level == 0);
    cells.chunk_by(|a, b| (a.level == 0) == (b.level == 0)).flat_map(move |group| {
        let last = group[group.len() - 1].start;
        group.chunk_by(|a, b| a.level == b.level).flat_map(move |run| {
            run.iter().enumerate().map(move |(i, c)| {
                let x = match c.level {
                    2 if i == 0 => run[run.len() - 1].right,
                    1 if ltr && c.start == last => group[0].left,
                    1 => c.right,
                    _ => c.left,
                };
                (c, x)
            })
        })
    })
}

pub(super) fn pen(cells: &[Cell], byte: usize) -> f32 {
    if let Some(native) = inuit_inaug::viewport() { return native.mixed_pen(cells, byte); }
    if let Some((_, x)) = stops(cells).find(|(c, _)| c.start <= byte && byte < c.end) { return x; }
    end_pen(cells)
}

pub(super) fn end_pen(cells: &[Cell]) -> f32 {
    let ltr = cells.first().is_some_and(|c| c.level == 0);
    if ltr { cells.last().map_or(0., |c| c.right) } else { cells.first().map_or(0., |c| c.left) }
}
