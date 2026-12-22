//! Cold host frames only. The layout pass still owns placement and checks
//! every shaping and line key, including the actual width after flex layout.

use super::{
    Face, Fonts, Kind, Measurer, SHAPINGS, Scratch, Screen, Shapings, Style, TextLayout,
    retained_bytes,
};
use inuit_text::shaping::{Runs, layout_runs_spaced};
use std::thread;

const MIN_TEXTS: usize = 16;
const MAX_TEXTS: usize = 128;
const MAX_BYTES: usize = 16 * 1024;
const WORK_ROOM: usize = 512 * 1024;

struct Job<'a> {
    text: &'a str,
    style: &'a Style,
    room: Option<f32>,
}

fn fixed_room(style: &Style) -> Option<f32> {
    let width = inuit_layout::fixed(style.width)?;
    let [_, right, _, left] = style.borders();
    let inset = (style.padding.left + left) + (style.padding.right + right);
    Some((width.max(0.) - inset).max(0.))
}

pub(super) fn prewarm(screen: &Screen<'_>, measurer: &mut Measurer<'_, '_>) {
    let cache = &measurer.shaped;
    if screen.nodes.len() < MIN_TEXTS || cache.bytes != retained_bytes(&cache.slots) {
        return;
    }

    // Borrow one set of resolved faces for the entire fork. A heading in a
    // different weight must not disqualify a list of body text below it.
    let mut groups = Vec::new();
    let mut jobs = Vec::new();
    let mut occupied = [false; SHAPINGS];
    let mut bytes = 0;
    for node in screen.nodes {
        let text = node.text;
        if node.kind != Kind::Text
            || !node.inline.is_empty()
            || node.multiline
            || text.is_empty()
            || text.len() > MAX_BYTES - bytes
        {
            continue;
        }
        let style = &node.style;
        let slot = Shapings::slot(text, style.font_size, style.font_weight, style.family);
        if occupied[slot] {
            continue;
        }
        occupied[slot] = true;
        bytes += text.len();
        let key = (style.family, style.font_weight, style.axes);
        if let Some((_, count)) = groups.iter_mut().find(|(face, _)| *face == key) {
            *count += 1;
        } else {
            groups.push((key, 1usize));
        }
        jobs.push(Job {
            text,
            style,
            room: fixed_room(style),
        });
        if jobs.len() == MAX_TEXTS || bytes == MAX_BYTES {
            break;
        }
    }
    let Some((key, count)) = groups.into_iter().max_by_key(|&(_, count)| count) else {
        return;
    };
    if count < MIN_TEXTS || !thread::available_parallelism().is_ok_and(|n| n.get() >= 2) {
        return;
    }
    jobs.retain(|job| (job.style.family, job.style.font_weight, job.style.axes) == key);

    // Do not trigger lazy emoji discovery out of layout order. Measurer::laid
    // resolves the actual text before every lookup and clears these results
    // if it adds a fallback, just as it does for serial cache entries.
    let (face, fallbacks) = measurer.faces("", key.0, key.1, key.2);
    let mut left = vec![0; WORK_ROOM];
    let mut right = vec![0; WORK_ROOM];
    let Some(results) = fork(&jobs, face, fallbacks, &mut left, &mut right) else {
        return;
    };
    for (job, (runs, lines)) in jobs.iter().zip(results) {
        #[cfg(test)]
        super::SHAPED.with_borrow_mut(|texts| texts.push(job.text.to_owned()));
        let Ok(entry) = measurer.shaped.kept(job.text, job.style, || runs) else {
            continue;
        };
        if let Some((room, laid)) = lines {
            #[cfg(test)]
            super::BROKEN.with_borrow_mut(|texts| texts.push(job.text.to_owned()));
            let more = entry.keep_lines(room, job.style.line_height, job.style.line_clamp, &laid);
            measurer.shaped.grew(more);
        }
    }
}

type Measured<'a> = (Runs, Option<(f32, TextLayout<'a>)>);

fn fork<'a>(
    jobs: &[Job<'_>],
    face: &Face<'_>,
    fallbacks: &[Face<'_>],
    left: &'a mut [u8],
    right: &'a mut [u8],
) -> Option<impl Iterator<Item = Measured<'a>> + use<'a>> {
    let (a, b) = jobs.split_at(jobs.len() / 2);
    thread::scope(move |scope| {
        let worker = thread::Builder::new()
            .spawn_scoped(scope, move || measure(a, face, fallbacks, left))
            .ok()?;
        let second = measure(b, face, fallbacks, right);
        Some(worker.join().ok()?.into_iter().chain(second))
    })
}

fn measure<'a>(
    jobs: &[Job<'_>],
    face: &Face<'_>,
    fallbacks: &[Face<'_>],
    storage: &'a mut [u8],
) -> Vec<Measured<'a>> {
    let mut scratch = Scratch::new(storage);
    jobs.iter()
        .map(|job| {
            let style = job.style;
            let runs = inuit_text::shape(face, fallbacks, job.text, style.font_size);
            // Unresolved widths and scratch exhaustion leave line breaking to
            // layout, which can still reuse the shaping.
            let lines = job.room.and_then(|room| {
                let laid = layout_runs_spaced(
                    face,
                    fallbacks,
                    job.text,
                    style.font_size,
                    style.letter_spacing,
                    room,
                    style.line_height,
                    style.line_clamp,
                    &runs,
                    &mut scratch,
                )
                .ok()?;
                Some((room, laid))
            });
            (runs, lines)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use inuit_core::tree::Size;

    #[test]
    fn fixed_siblings_match_serial_lines_and_auto_only_shapes() {
        let face = Face::new(
            include_bytes!("../../../examples/fonts/Geist-Regular.ttf"),
            0,
            400,
        )
        .unwrap();
        let mut style = Style::plain_text(1.);
        style.width = Size::Points(90.);
        style.padding.left = 3.;
        style.padding.right = 7.;
        style.letter_spacing = 1.;
        style.line_height = Some(20.);
        style.line_clamp = 2;
        let text = "A line with enough words to wrap";
        let jobs = [
            Job {
                text,
                style: &style,
                room: fixed_room(&style),
            },
            Job {
                text: "Auto",
                style: &style,
                room: None,
            },
        ];
        let mut storage = vec![0; WORK_ROOM];
        let mut other = vec![0; WORK_ROOM];
        let results: Vec<_> = fork(&jobs, &face, &[], &mut storage, &mut other)
            .unwrap()
            .collect();
        let mut serial = vec![0; WORK_ROOM];
        let expected = layout_runs_spaced(
            &face,
            &[],
            text,
            style.font_size,
            1.,
            80.,
            Some(20.),
            2,
            &inuit_text::shape(&face, &[], text, style.font_size),
            &mut Scratch::new(&mut serial),
        )
        .unwrap();
        assert_eq!(results[0].1, Some((80., expected)));
        assert!(results[1].1.is_none());
        assert!(!results[1].0.glyphs.is_empty());
    }

    #[test]
    fn exhausted_worker_scratch_still_returns_the_shaping() {
        let face = Face::new(
            include_bytes!("../../../examples/fonts/Geist-Regular.ttf"),
            0,
            400,
        )
        .unwrap();
        let style = Style::plain_text(1.);
        let job = Job {
            text: "Label",
            style: &style,
            room: Some(80.),
        };
        let short = measure(&[job], &face, &[], &mut []);
        assert!(short[0].1.is_none());
        assert!(!short[0].0.glyphs.is_empty());
    }
}
