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

/// Prehodi okna, dokler naročene sličice niso narisane.
fn wait(ctx: &egui::Context, thumbs: &mut Thumbs, mut frame: impl FnMut(&egui::Context, &mut Thumbs)) {
    for _ in 0..2000 {
        let _ = ctx.run(Default::default(), |ctx| frame(ctx, thumbs));
        if thumbs.pending() == 0 {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("sličice niso bile narisane");
}

#[test]
fn a_list_picture_is_never_drawn_in_the_thread_of_the_window() {
    let t = builtin("klasicna-okrogla-60").unwrap();
    let (ctx, mut thumbs) = (egui::Context::default(), Thumbs::with_size(8, 16.0));
    let window = std::thread::current().id();
    let (told, drawn_in) = std::sync::mpsc::channel();
    let mut first = None;
    let mut shown = None;
    wait(&ctx, &mut thumbs, |ctx, thumbs| {
        let picture = thumbs.ask(ctx, "a", true, || {
            let (t, told) = (t.clone(), told.clone());
            Box::new(move || {
                told.send(std::thread::current().id()).unwrap();
                render(&t, &Fields::reference().values(), &Options::default())
            })
        });
        first.get_or_insert(picture.is_some());
        shown = picture.map(|p| p.texture.size());
    });
    // prvi prehod okna ne čaka: sličice še ni
    assert_eq!(first, Some(false));
    let _ = ctx.run(Default::default(), |ctx| shown = thumbs.ask(ctx, "a", true, || unreachable!()).map(|p| p.texture.size()));
    assert_eq!(shown, Some([16, 16]));
    let threads: Vec<_> = drawn_in.try_iter().collect();
    assert_eq!(threads.len(), 1, "narisana natanko enkrat");
    assert_ne!(threads[0], window);
}

#[test]
fn a_broken_design_leaves_an_empty_picture_and_the_next_one_is_still_drawn() {
    let t = builtin("klasicna-okrogla-60").unwrap();
    let (ctx, mut thumbs) = (egui::Context::default(), Thumbs::with_size(8, 16.0));
    let mut sizes = (None, None);
    wait(&ctx, &mut thumbs, |ctx, thumbs| {
        let broken = thumbs.ask(ctx, "pokvarjen", true, || Box::new(|| panic!("napaka v izrisu")));
        let t = t.clone();
        let good = thumbs.ask(ctx, "dober", true, || Box::new(move || render(&t, &Fields::reference().values(), &Options::default())));
        sizes = (broken.map(|p| p.texture.size()), good.map(|p| p.texture.size()));
    });
    let _ = ctx.run(Default::default(), |ctx| {
        let size = |thumbs: &mut Thumbs, key| thumbs.ask(ctx, key, true, || unreachable!()).map(|p| p.texture.size());
        sizes = (size(&mut thumbs, "pokvarjen"), size(&mut thumbs, "dober"));
    });
    assert_eq!(sizes, (Some([1, 1]), Some([16, 16])));
}

#[test]
fn the_key_of_a_place_follows_the_design_and_the_content() {
    let t = builtin("klasicna-okrogla-60").unwrap();
    let mut thumbs = Thumbs::with_size(8, 16.0);
    let fields = Fields::reference();
    let key = thumbs.key_at("kartica", &t, &fields);
    assert_eq!(key, Thumbs::key(&t, &fields));
    assert_eq!(thumbs.key_at("kartica", &t, &fields), key);
    let other = Fields { lot: "L-drug".into(), ..fields.clone() };
    assert_eq!(thumbs.key_at("kartica", &t, &other), Thumbs::key(&t, &other));
    assert_ne!(thumbs.key_at("kartica", &t, &other), key);
    let mut renamed = t.clone();
    renamed.description.push_str(" drugače");
    assert_eq!(thumbs.key_at("kartica", &renamed, &fields), Thumbs::key(&renamed, &fields));
}

#[test]
fn a_new_size_draws_the_pictures_again() {
    let t = builtin("klasicna-okrogla-60").unwrap();
    let (ctx, mut thumbs) = (egui::Context::default(), Thumbs::with_size(8, 16.0));
    let ask = |ctx: &egui::Context, thumbs: &mut Thumbs| {
        let t = t.clone();
        thumbs.ask(ctx, "a", true, || Box::new(move || render(&t, &Fields::reference().values(), &Options::default()))).map(|p| p.texture.size())
    };
    let drawn = |thumbs: &mut Thumbs| {
        let mut size = None;
        wait(&ctx, thumbs, |ctx, thumbs| size = ask(ctx, thumbs));
        let _ = ctx.run(Default::default(), |ctx| size = ask(ctx, thumbs));
        size
    };
    assert_eq!(drawn(&mut thumbs), Some([16, 16]));
    thumbs.fit(32.0, 24.0);
    // okrogla nalepka v okvirju 32 x 24 pik
    assert_eq!(drawn(&mut thumbs), Some([24, 24]));
}
