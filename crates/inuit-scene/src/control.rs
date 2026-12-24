//! Caller-owned path controls. Register before layout, then build the scene
//! from [`Registered::draw`]. Only ordinary records and masks reach replay.

use super::{Full, Kind, Layout, Rect, Scratch, Screen, path::Command};
use inuit_core::tree::Size;

/// A binding to an application's control, for example a compiled Inauguration
/// producer. The application owns the state and lends it for registration.
pub trait Control {
    /// Natural width and height in device pixels, before layout constraints.
    fn measure(&self) -> (f32, f32);

    /// Return local quarter-pixel commands for the final device rectangle.
    /// Empty boxes skip this call. The image supplies colour, stroke and fill rule.
    fn draw<'a>(&self, rect: Rect, scratch: &mut Scratch<'a>) -> Result<&'a [Command], Full>;

    /// Activate once. Register again if this changes the natural size.
    fn press(&mut self);
}

/// One path image, the sole child of a button. The label and action replace
/// the button's defaults for this registration only.
pub struct Registration<'a> {
    pub image: u32,
    pub name: &'a str,
    pub event: &'a str,
    pub control: &'a mut dyn Control,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Missing or duplicate path, wrong parent, empty label or action, or
    /// a negative or non-finite measurement. The value is the image index.
    Invalid(u32),
    Full(Full),
}

/// A measured tree and its borrowed input handlers. Use the layout made
/// from this tree for both drawing and hit testing.
pub struct Registered<'a, 'r, 'c> {
    screen: Screen<'a>,
    entries: &'r mut [Registration<'c>],
}

/// Copy the nodes, labels and actions once into caller storage. The original tree, ordinary
/// images and unrelated paths remain available to other consumers.
pub fn register<'a, 'r, 'c>(
    screen: &Screen<'a>,
    entries: &'r mut [Registration<'c>],
    scratch: &mut Scratch<'a>,
) -> Result<Registered<'a, 'r, 'c>, Error> {
    let nodes = scratch.put_slice_mut(screen.nodes).map_err(Error::Full)?;
    for (i, entry) in entries.iter().enumerate() {
        let id = entry.image;
        let invalid = Error::Invalid(id);
        let image = nodes.get_mut(id as usize).ok_or(invalid)?;
        if image.kind != Kind::Image
            || !image.src.starts_with("path:")
            || screen.paths.binary_search_by_key(&id, |p| p.0).is_err()
            || entries.iter().take(i).any(|other| other.image == id)
            || entry.name.trim().is_empty()
            || entry.event.trim().is_empty()
            || image.is_pressable()
        {
            return Err(invalid);
        }
        let (w, h) = entry.control.measure();
        for (axis, length) in [(&mut image.style.width, w), (&mut image.style.height, h)] {
            if !length.is_finite() || length < 0. {
                return Err(invalid);
            }
            if matches!(axis, Size::Auto | Size::Fit) {
                *axis = Size::Points(length);
            }
        }
        let parent = image.parent;
        let button = nodes.get_mut(parent as usize).ok_or(invalid)?;
        if button.kind != Kind::Button || button.child_count != 1 || button.first_child != id {
            return Err(invalid);
        }
        button.name = scratch.put_str(entry.name).map_err(Error::Full)?;
        button.event = scratch.put_str(entry.event).map_err(Error::Full)?;
    }
    Ok(Registered {
        screen: Screen { nodes, ..*screen },
        entries,
    })
}

impl<'a> Registered<'a, '_, '_> {
    /// The measured screen for ordinary layout and accessibility traversal.
    pub fn screen(&self) -> &Screen<'a> {
        &self.screen
    }

    /// Generate a frame in fresh scratch. Copy records and mask pixels before
    /// reusing that storage. A failed draw never edits the registered screen.
    pub fn draw<'f>(&self, layout: &Layout, scratch: &mut Scratch<'f>) -> Result<Screen<'f>, Full>
    where
        'a: 'f,
    {
        let paths = scratch.put_slice_mut(self.screen.paths)?;
        for entry in self.entries.iter() {
            let rect = layout
                .nodes
                .get(entry.image as usize)
                .ok_or(Full { needed: usize::MAX })?
                .rect;
            if rect.w > 0.
                && rect.h > 0.
                && let Ok(i) = paths.binary_search_by_key(&entry.image, |p| p.0)
                && let Some(path) = paths.get_mut(i)
            {
                path.1 = entry.control.draw(rect, scratch)?;
            }
        }
        Ok(Screen {
            paths,
            ..self.screen
        })
    }

    /// Return false for misses and ordinary buttons so the application can
    /// continue routing input. Layout excludes covered, clipped and disabled buttons.
    pub fn press(&mut self, layout: &Layout, x: f32, y: f32) -> bool {
        let Some(hit) = layout.hit_pressable(&self.screen, x, y) else {
            return false;
        };
        for entry in self.entries.iter_mut() {
            if self
                .screen
                .node(entry.image)
                .is_some_and(|image| image.parent == hit)
            {
                entry.control.press();
                return true;
            }
        }
        false
    }
}
