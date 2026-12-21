//! The layout of the structures of the interface, as `docs/design/abi.md`
//! publishes them. A guest that is not written in Rust reads them at these
//! places, so a change here is a change of the interface.

use core::mem::{align_of, offset_of, size_of};
use inuit_abi::{ControlExport, ControlRecord, FocusReport, CONTROL_VERSION};

use inuit_abi::{EditReport, EditRequest, PageExport, PaintRequest, RenderCache, RenderReport, RenderRequest, SceneExport, SCENE_VERSION};

#[test]
fn the_structures_have_the_published_size_and_alignment() {
    assert_eq!(size_of::<RenderRequest>(), 88);
    assert_eq!(align_of::<RenderRequest>(), 8);
    assert_eq!(size_of::<RenderReport>(), 20);
    assert_eq!(align_of::<RenderReport>(), 4);
    assert_eq!(size_of::<SceneExport>(), 68);
    assert_eq!(align_of::<SceneExport>(), 4);
    assert_eq!(size_of::<PageExport>(), 32);
    assert_eq!(align_of::<PageExport>(), 4);
    assert_eq!(size_of::<PaintRequest>(), 72);
    assert_eq!(align_of::<PaintRequest>(), 8);
    assert_eq!(size_of::<EditRequest>(), 56);
    assert_eq!(align_of::<EditRequest>(), 8);
    assert_eq!(size_of::<EditReport>(), 16);
    assert_eq!(align_of::<EditReport>(), 4);
    assert_eq!(size_of::<RenderCache>(), 48);
    assert_eq!(align_of::<RenderCache>(), 8);
    assert_eq!(SCENE_VERSION, 1);
    assert_eq!(CONTROL_VERSION, 1);
    assert_eq!((size_of::<ControlExport>(), align_of::<ControlExport>()), (44, 4));
    assert_eq!((size_of::<ControlRecord>(), align_of::<ControlRecord>()), (64, 4));
    assert_eq!((size_of::<FocusReport>(), align_of::<FocusReport>()), (20, 4));
}

#[test]
fn every_field_is_at_the_place_the_document_names() {
    assert_eq!(offset_of!(RenderRequest, view_ir), 0);
    assert_eq!(offset_of!(RenderRequest, view_ir_len), 8);
    assert_eq!(offset_of!(RenderRequest, context), 16);
    assert_eq!(offset_of!(RenderRequest, context_len), 24);
    assert_eq!(offset_of!(RenderRequest, width), 28);
    assert_eq!(offset_of!(RenderRequest, height), 32);
    assert_eq!(offset_of!(RenderRequest, scale), 36);
    assert_eq!(offset_of!(RenderRequest, font), 40);
    assert_eq!(offset_of!(RenderRequest, font_len), 48);
    assert_eq!(offset_of!(RenderRequest, font_index), 52);
    assert_eq!(offset_of!(RenderRequest, scratch), 56);
    assert_eq!(offset_of!(RenderRequest, scratch_len), 64);
    assert_eq!(offset_of!(RenderRequest, pixels), 72);
    assert_eq!(offset_of!(RenderRequest, stride), 80);

    assert_eq!(offset_of!(RenderReport, code), 0);
    assert_eq!(offset_of!(RenderReport, node), 4);
    assert_eq!(offset_of!(RenderReport, needed), 8);
    assert_eq!(offset_of!(RenderReport, records), 12);
    assert_eq!(offset_of!(RenderReport, warnings), 16);

    assert_eq!(offset_of!(SceneExport, size), 0);
    assert_eq!(offset_of!(SceneExport, version), 4);
    assert_eq!(offset_of!(SceneExport, code), 8);
    assert_eq!(offset_of!(SceneExport, node), 12);
    assert_eq!(offset_of!(SceneExport, needed), 16);
    assert_eq!(offset_of!(SceneExport, width), 20);
    assert_eq!(offset_of!(SceneExport, height), 24);
    assert_eq!(offset_of!(SceneExport, scale), 28);
    assert_eq!(offset_of!(SceneExport, records), 32);
    assert_eq!(offset_of!(SceneExport, record_offset), 36);
    assert_eq!(offset_of!(SceneExport, record_size), 40);
    assert_eq!(offset_of!(SceneExport, masks), 44);
    assert_eq!(offset_of!(SceneExport, pictures), 48);
    assert_eq!(offset_of!(SceneExport, page_offset), 52);
    assert_eq!(offset_of!(SceneExport, page_size), 56);
    assert_eq!(offset_of!(SceneExport, used), 60);
    assert_eq!(offset_of!(SceneExport, warnings), 64);

    assert_eq!(offset_of!(PageExport, format), 0);
    assert_eq!(offset_of!(PageExport, width), 4);
    assert_eq!(offset_of!(PageExport, height), 8);
    assert_eq!(offset_of!(PageExport, stride), 12);
    assert_eq!(offset_of!(PageExport, offset), 16);
    assert_eq!(offset_of!(PageExport, length), 20);

    assert_eq!(offset_of!(PaintRequest, records), 0);
    assert_eq!(offset_of!(PaintRequest, records_len), 8);
    assert_eq!(offset_of!(PaintRequest, pages), 16);
    assert_eq!(offset_of!(PaintRequest, masks), 24);
    assert_eq!(offset_of!(PaintRequest, pictures), 28);
    assert_eq!(offset_of!(PaintRequest, base), 32);
    assert_eq!(offset_of!(PaintRequest, base_len), 40);
    assert_eq!(offset_of!(PaintRequest, pixels), 48);
    assert_eq!(offset_of!(PaintRequest, stride), 56);
    assert_eq!(offset_of!(PaintRequest, width), 60);
    assert_eq!(offset_of!(PaintRequest, height), 64);

    assert_eq!(offset_of!(EditRequest, text), 0);
    assert_eq!(offset_of!(EditRequest, text_len), 8);
    assert_eq!(offset_of!(EditRequest, caret), 12);
    assert_eq!(offset_of!(EditRequest, anchor), 16);
    assert_eq!(offset_of!(EditRequest, op), 20);
    assert_eq!(offset_of!(EditRequest, inserted), 24);
    assert_eq!(offset_of!(EditRequest, inserted_len), 32);
    assert_eq!(offset_of!(EditRequest, extend), 36);
    assert_eq!(offset_of!(EditRequest, out), 40);
    assert_eq!(offset_of!(EditRequest, out_len), 48);
    assert_eq!(offset_of!(EditReport, code), 0);
    assert_eq!(offset_of!(EditReport, needed), 4);
    assert_eq!(offset_of!(EditReport, caret), 8);
    assert_eq!(offset_of!(EditReport, anchor), 12);

    assert_eq!(offset_of!(RenderCache, data), 0);
    assert_eq!(offset_of!(RenderCache, len), 8);
    assert_eq!(offset_of!(RenderCache, font_revision), 16);
    assert_eq!(offset_of!(RenderCache, repainted), 24);
    assert_eq!(offset_of!(RenderCache, reused), 32);
    assert_eq!(offset_of!(RenderCache, needed), 36);
    assert_eq!(offset_of!(RenderCache, rasterized), 40);
    assert_eq!(offset_of!(RenderCache, measured), 44);

    assert_eq!(offset_of!(ControlExport, size), 0);
    assert_eq!(offset_of!(ControlExport, version), 4);
    assert_eq!(offset_of!(ControlExport, code), 8);
    assert_eq!(offset_of!(ControlExport, node), 12);
    assert_eq!(offset_of!(ControlExport, needed), 16);
    assert_eq!(offset_of!(ControlExport, records), 20);
    assert_eq!(offset_of!(ControlExport, record_offset), 24);
    assert_eq!(offset_of!(ControlExport, record_size), 28);
    assert_eq!(offset_of!(ControlExport, text_offset), 32);
    assert_eq!(offset_of!(ControlExport, text_len), 36);
    assert_eq!(offset_of!(ControlExport, used), 40);

    assert_eq!(offset_of!(ControlRecord, version), 0);
    assert_eq!(offset_of!(ControlRecord, id), 4);
    assert_eq!(offset_of!(ControlRecord, path_offset), 8);
    assert_eq!(offset_of!(ControlRecord, path_len), 12);
    assert_eq!(offset_of!(ControlRecord, key_offset), 16);
    assert_eq!(offset_of!(ControlRecord, key_len), 20);
    assert_eq!(offset_of!(ControlRecord, role), 24);
    assert_eq!(offset_of!(ControlRecord, name_offset), 28);
    assert_eq!(offset_of!(ControlRecord, name_len), 32);
    assert_eq!(offset_of!(ControlRecord, flags), 36);
    assert_eq!(offset_of!(ControlRecord, x), 40);
    assert_eq!(offset_of!(ControlRecord, y), 44);
    assert_eq!(offset_of!(ControlRecord, w), 48);
    assert_eq!(offset_of!(ControlRecord, h), 52);
    assert_eq!(offset_of!(ControlRecord, action_offset), 56);
    assert_eq!(offset_of!(ControlRecord, action_len), 60);

    assert_eq!(offset_of!(FocusReport, code), 0);
    assert_eq!(offset_of!(FocusReport, node), 4);
    assert_eq!(offset_of!(FocusReport, needed), 8);
    assert_eq!(offset_of!(FocusReport, handled), 12);
    assert_eq!(offset_of!(FocusReport, id), 16);
}
