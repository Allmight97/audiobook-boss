use super::*;

#[test]
fn several_selected_titles_show_a_cover_only_when_theirs_match() {
    let mut desk = two_books();
    assert_eq!(desk.cover(), Some(vec![7, 7, 7]));

    desk.select(&[1]).expect("select beta");
    desk.state.apply_cover(vec![9]);
    desk.select(&[0, 1]).expect("select both");

    assert_eq!(desk.cover(), None);
}

#[test]
fn with_nothing_selected_the_first_valid_title_cover_shows() {
    let mut desk = Desk::open(
        &[("alpha", Some(alpha_tags())), ("beta", Some(beta_tags()))],
        &[],
    );
    assert_eq!(desk.cover(), Some(vec![7, 7, 7]));
}

#[test]
fn saving_one_cover_changes_only_that_source_address() {
    let mut desk = Desk::open(
        &[("alpha", Some(alpha_tags())), ("beta", Some(beta_tags()))],
        &[0],
    );
    let (alpha, beta) = (desk.source_cover("alpha"), desk.source_cover("beta"));
    assert!(alpha.is_some() && beta.is_some());

    desk.type_into(MetadataField::Genre, "Mystery");
    desk.save(&[]).expect("tag save");
    assert_eq!(desk.source_cover("alpha"), alpha);

    desk.state.apply_cover(vec![1]);
    desk.save(&[]).expect("cover save");
    assert_ne!(desk.source_cover("alpha"), alpha);
    assert_eq!(desk.source_cover("beta"), beta);
}

#[test]
fn a_source_never_offers_an_address_it_offered_for_another_image() {
    let mut desk = Desk::open(&[("alpha", Some(alpha_tags()))], &[0]);
    let mut offered = vec![desk.source_cover("alpha")];
    for byte in [1, 2] {
        desk.state.apply_cover(vec![byte]);
        desk.save(&[]).expect("cover save");
        offered.push(desk.source_cover("alpha"));
    }

    desk.change(|set| {
        set.remove_file(0);
    })
    .expect("remove");
    desk.import(&[("alpha", Some(alpha_tags()))]);
    assert_eq!(
        desk.source_cover("alpha"),
        offered.last().cloned().flatten()
    );

    let distinct: HashSet<_> = offered.iter().collect();
    assert_eq!(distinct.len(), offered.len());
}

#[test]
fn a_cover_written_after_its_title_was_grouped_gives_the_anchor_a_new_address() {
    let mut desk = Desk::open(
        &[("alpha", Some(alpha_tags())), ("beta", Some(beta_tags()))],
        &[0],
    );
    desk.state.apply_cover(vec![1]);
    let reading = HashSet::from([path("alpha")]);
    desk.save_during(&reading, &[], &[]).expect("save waits");
    desk.select(&[0, 1]).expect("select both");
    desk.change(|set| {
        set.group_selected();
    })
    .expect("group");
    let anchor = desk.source_cover("alpha");

    desk.exports_now_reading(&HashSet::new());

    assert_eq!(desk.written.len(), 1, "the waiting write ran");
    assert_ne!(desk.source_cover("alpha"), anchor);
}

#[test]
fn a_cover_changed_while_a_save_ran_is_still_unsaved_afterward() {
    let mut desk = Desk::open(&[("alpha", Some(alpha_tags()))], &[0]);
    desk.state.apply_cover(vec![1]);
    let plan = desk
        .state
        .begin_save(&HashSet::new(), |_| false)
        .expect("save begins");
    desk.state.apply_cover(vec![2]);

    let epoch = desk.state.epoch;
    desk.state.finish_save(
        epoch,
        &plan,
        OutputEdits::default(),
        Ok(written_batch(&plan.immediate)),
    );
    desk.state.settle();

    assert!(desk.metadata().cover.custom);
    assert_eq!(
        desk.pending("alpha").and_then(|patch| patch.cover_art),
        Some(PatchOp::Set(vec![2]))
    );
    assert_eq!(desk.cover(), Some(vec![2]));
}
