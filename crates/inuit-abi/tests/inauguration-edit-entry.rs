//! Compare the C entries, including every byte beyond the edited text.

#[path = "common/edit_entry.rs"]
mod edit_entry;

#[test]
fn edit_entries_agree() {
    let Some(binding) = inuit_inaug::edit() else {
        println!("inaug/edit.in is not linked, so no edit entries were compared. The build of inuit-inaug links it when it finds Inauguration's compiler.");
        return;
    };
    let source = include_str!("../../../inaug/edit.in");
    assert_eq!(binding.kept(), source.lines().filter(|line| line.starts_with("fn ")).count());
    let initial = [11, 22, 33, 44];
    let cases = edit_entry::for_each(initial, |case, expected| {
        assert_eq!(case.run(binding.entry, initial), expected, "{case:?}");
    });
    println!("{cases} edit cases compared: return codes, reports and entire output buffers agree.");
}
