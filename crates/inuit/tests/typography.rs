use inuit::Host;

#[test]
fn changing_width_weight_and_tracking_on_one_host_matches_fresh_ink() {
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let host = || Host::new(font.to_vec(), 0).unwrap();
    let draw = |host: &mut Host, classes: &str| {
        let source = format!("span text-[32px] {classes} \"AAAA\"");
        let ir = inuit_crepus::lower_for_inuit(&source).unwrap();
        let frame = host.frame(ir.as_bytes(), b"{}", 320., 70., 1.).unwrap();
        let text = frame.layout.nodes.iter().find_map(|n| n.text).unwrap();
        (text.width, inuit::software(&frame))
    };
    let mut live = host();
    let regular = draw(&mut live, "font-[537] wdth-[100]");
    let narrow = draw(&mut live, "font-[537] wdth-[75]");
    assert!(narrow.0 < regular.0);
    assert!(narrow == draw(&mut host(), "font-[537] wdth-[75]"));
    let heavier = draw(&mut live, "font-[583] wdth-[75]");
    assert!(heavier.1 != narrow.1);
    let spaced = draw(&mut live, "font-[537] wdth-[100] tracking-[2px]");
    assert!((spaced.0 - regular.0 - 6.).abs() < 0.01);
    assert!(draw(&mut live, "font-[537] wdth-[100]") == regular);
}

#[test]
fn geist_bold_has_more_ink_in_either_cache_order() {
    let font = include_bytes!("../../../examples/fonts/Geist[wght].ttf");
    #[cfg(target_os = "macos")]
    let metal = inuit_gpu::metal::Renderer::new().ok();
    for tag in ["span", "button"] {
        let draw = |host: &mut Host, weight: &str| {
            let source = format!(
                "vstack bg-[#ffffff] items-start\n  {tag} w-[160px] h-[48px] text-[18px] font-{weight} bg-[#ffffff] text-[#000000] \"Register\""
            );
            let ir = inuit_crepus::lower_for_inuit(&source).unwrap();
            let frame = host.frame(ir.as_bytes(), b"{}", 320., 96., 2.).unwrap();
            let label = frame
                .screen
                .nodes
                .iter()
                .find(|n| n.text == "Register")
                .unwrap();
            assert_eq!(
                label.style.font_weight,
                if weight == "bold" { 700 } else { 400 }
            );
            let mut images = vec![inuit::software(&frame)];
            #[cfg(target_os = "macos")]
            if let Some(renderer) = &metal {
                let source = inuit_gpu::Source {
                    records: frame.records,
                    masks: &frame.pages,
                    pictures: &frame.images,
                    marks: &frame.marks,
                };
                images.push(renderer.render(&source, 320, 96).unwrap().pixels);
            }
            images
        };
        let mut a = Host::new(font.to_vec(), 0).unwrap();
        let mut b = Host::new(font.to_vec(), 0).unwrap();
        let regular = draw(&mut a, "normal");
        let bold = draw(&mut a, "bold");
        assert!(bold == draw(&mut b, "bold"));
        assert!(regular == draw(&mut b, "normal"));
        for (backend, (light, heavy)) in regular.iter().zip(&bold).enumerate() {
            let ink = |image: &[u8]| {
                image
                    .chunks_exact(4)
                    .map(|p| u64::from(255 - p[0]))
                    .sum::<u64>()
            };
            let (normal, bold) = (ink(light), ink(heavy));
            eprintln!(
                "{tag} {}: {normal} -> {bold}",
                ["software", "Metal"][backend]
            );
            assert!(normal > 0 && bold > normal);
        }
    }
}
