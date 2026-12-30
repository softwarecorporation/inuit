//! Identical inputs for the linked library and the freestanding object.
#[path = "../../src/viewport.rs"]
mod rust;
use inuit_core::math::Rect;

#[derive(Clone, Copy, Debug)]
pub struct ClipRadiiCase {
    pub clip: bool,
    pub corners: Option<[f32; 4]>,
    pub corner_radius: f32,
}

impl ClipRadiiCase {
    pub fn expected(&self) -> Option<[u32; 4]> {
        rust::clip_radii(self.clip, self.corners, self.corner_radius)
            .map(|radii| radii.map(f32::to_bits))
    }
}

pub fn clip_radii_cases() -> impl Iterator<Item = ClipRadiiCase> {
    let subnormal = f32::from_bits(1);
    let qnan = f32::from_bits(0x7fc0_1234);
    let neg_nan = f32::from_bits(0xffc0_0001);
    let corner_sets = [
        // Asymmetric radii: single active corner in each slot and distinct tuples.
        Some([4., 0., 0., 0.]),
        Some([0., 4., 0., 0.]),
        Some([0., 0., 4., 0.]),
        Some([0., 0., 0., 4.]),
        Some([1., 2.5, 3.75, 4.25]),
        Some([0., 12., 0.25, 8.]),
        Some([5., -0.0, -1., qnan]),
        Some([-1., subnormal, -0.0, f32::NEG_INFINITY]),
        Some([qnan, -2., f32::INFINITY, -0.0]),
        // Explicit non-positive corners must not fall back to corner_radius.
        Some([0.; 4]),
        Some([-0.0, -1., qnan, f32::NEG_INFINITY]),
        Some([neg_nan, 0., -0.0, -subnormal]),
        // Fallback to uniform corner_radius.
        None,
    ];
    let fallbacks = [
        0.,
        -0.0,
        -2.5,
        subnormal,
        f32::MIN_POSITIVE,
        0.25,
        6.,
        f32::MAX,
        f32::INFINITY,
        f32::NEG_INFINITY,
        qnan,
        neg_nan,
    ];
    [false, true].into_iter().flat_map(move |clip| {
        corner_sets.into_iter().flat_map(move |corners| {
            fallbacks.into_iter().map(move |corner_radius| ClipRadiiCase {
                clip,
                corners,
                corner_radius,
            })
        })
    })
}

pub struct Sample {
    pub rect: [f32; 4],
    pub radii: [f32; 4],
    pub point: [f32; 2],
}

impl Sample {
    pub fn expected(&self) -> bool {
        rust::rounded(self.rect, self.radii, self.point[0], self.point[1])
    }
}

pub fn samples() -> impl Iterator<Item = Sample> {
    // Half-pixel grid across all four corners, the midlines and outer edges.
    let grid = [
        ([0., 0., 12., 10.], [5., 0., 2., 1.]),
        ([-3.25, 2.5, 10., 12.], [0.25, 20., 4.5, 0.]),
        ([0., 0., 8., 4.], [f32::NAN, -1., f32::INFINITY, 0.]),
        ([0., 0., 0., 4.], [2.; 4]),
    ]
    .into_iter()
    .flat_map(|(rect, radii)| {
        (-1..=25).flat_map(move |y| {
            (-1..=25).map(move |x| Sample {
                rect,
                radii,
                point: [rect[0] + x as f32 * 0.5, rect[1] + y as f32 * 0.5],
            })
        })
    });
    // (2, 1) lies on the 3-4-5 arc. Probe adjacent floats on either side.
    grid.chain(
        [2.0f32.next_down(), 2., 2.0f32.next_up(), f32::NAN].map(|x| Sample {
            rect: [0., 0., 10., 10.],
            radii: [5.; 4],
            point: [x, 1.],
        }),
    )
}

#[derive(Debug)]
pub struct Case {
    pub rect: [f32; 4],
    pub view: [f32; 4],
    pub effects: [f32; 4],
}

impl Case {
    pub fn expected(&self) -> [u64; 12] {
        let [x, y, w, h] = self.rect;
        let [left, top, width, height] = self.view;
        let rect = Rect::new(x, y, w, h);
        let view = Rect::new(left, top, width, height);
        let mut words = [u64::MAX; 12];
        words[0] = rust::offscreen(rect, self.view, self.effects) as u64;
        words[1] = rust::outside(y, h, self.effects[0], top, height) as u64;
        for (i, effects) in [(2, None), (7, Some(self.effects))] {
            let part = rust::visible(rect, view, effects);
            words[i] = part.is_some() as u64;
            if let Some(r) = part {
                words[i + 1..i + 5]
                    .copy_from_slice(&[r.x, r.y, r.w, r.h].map(|n| u64::from(n.to_bits())));
            }
        }
        words
    }
}

pub fn cases() -> impl Iterator<Item = Case> {
    let view = [3., -5., 64., 32.];
    // Exact contact and quarter pixels either side, with and without effects.
    let edges = [
        [0.; 4],
        [1.5, 0., 0., 0.],
        [5., 2., -7., 3.],
        [16., 4., 2., -15.],
    ]
    .into_iter()
    .flat_map(move |effects| {
        let [focus, blur, dx, dy]: [f32; 4] = effects;
        let pad = focus.max(blur + dx.abs().max(dy.abs()));
        [0., focus, pad, pad + 1.].into_iter().flat_map(move |p| {
            [-0.25, 0., 0.25].into_iter().flat_map(move |d| {
                [
                    [-1. - p + d, 0., 4., 2.],
                    [67. + p + d, 0., 4., 2.],
                    [5., -7. - p + d, 4., 2.],
                    [5., 27. + p + d, 4., 2.],
                ]
                .map(|rect| Case {
                    rect,
                    view,
                    effects,
                })
            })
        })
    });
    let special = [
        [0.; 4],
        [4., 5., -1., 3.],
        [4., 5., 3., 0.],
        [5., 6., f32::MAX, f32::MAX],
        [f32::MAX; 4],
        [3., -5., 0.125, 0.25],
    ]
    .into_iter()
    .flat_map(move |rect| {
        [
            Case {
                rect,
                view,
                effects: [0.; 4],
            },
            Case {
                rect: view,
                view: rect,
                effects: [0.; 4],
            },
        ]
    });
    let mut seed = 47u32;
    let mut number = move || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 16) as f32 / 257.
    };
    edges.chain(special).chain((0..4096).map(move |_| Case {
        rect: [number() - 128., number() - 128., number(), number()],
        view: [number() - 128., number() - 128., number(), number()],
        effects: [
            number() / 16.,
            number() / 8.,
            number() - 128.,
            number() - 128.,
        ],
    }))
}
