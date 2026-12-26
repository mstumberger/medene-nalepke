//! Sličice: seznam, daljši od zaloge, se ne izrisuje znova ob vsakem prehodu okna.
use eframe::egui;
use medene_nalepke::app::Thumbs;
use medene_nalepke::model::Fields;
use medene_nalepke::render::{render, Options};
use medene_nalepke::template::builtin;

#[test]
fn a_list_longer_than_the_cache_is_drawn_once_and_old_pictures_are_dropped_later() {
    let t = builtin("klasicna-okrogla-60").unwrap();
    let (ctx, mut thumbs, mut drawn) = (egui::Context::default(), Thumbs::with_size(2, 16.0), 0);
    let mut pass = |keys: &[&str]| {
        let _ = ctx.run(Default::default(), |ctx| {
            for key in keys {
                let _ = thumbs.get(ctx, key, || {
                    drawn += 1;
                    render(&t, &Fields::reference().values(), &Options::default())
                });
            }
        });
        drawn
    };
    assert_eq!(pass(&["a", "b", "c"]), 3);
    assert_eq!(pass(&["a", "b", "c"]), 3);
    // »a« in »b« nekaj prehodov nista na zaslonu, zato ob novi sličici odpadeta
    pass(&["c"]);
    pass(&["c"]);
    assert_eq!(pass(&["c", "d"]), 4);
    assert_eq!(pass(&["a"]), 5);
}
