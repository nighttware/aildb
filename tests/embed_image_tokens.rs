//! The most tokens of a model that a picture is made: what the
//! engine does to the points of a picture that a model would make
//! more tokens than were asked for, computed without a model, and
//! with a model of images the tokens that a picture much longer than
//! it is high is made, counted as the model is given them.

mod common;

use aildb::embed::points::{shorter, shrink};

/// A picture of one value for the three of each point.
fn grey(values: &[u8]) -> Vec<u8> {
    values.iter().flat_map(|v| [*v, *v, *v]).collect()
}

#[test]
fn the_points_of_a_picture_are_made_fewer_by_their_mean() {
    // four points in a row made two, and two made one
    let row = grey(&[0, 100, 200, 250]);
    assert_eq!(shrink(&row, 4, 1, 2, 1).unwrap(), grey(&[50, 225]));
    assert_eq!(shrink(&row, 4, 1, 1, 1).unwrap(), grey(&[138]));
    // three made two: each of the two covers a point and a half
    let row = grey(&[30, 90, 240]);
    assert_eq!(shrink(&row, 3, 1, 2, 1).unwrap(), grey(&[50, 190]));
    // a column as a row
    assert_eq!(shrink(&row, 1, 3, 1, 2).unwrap(), grey(&[50, 190]));
    // both sides at once, and each value of a point by itself
    let square = [[10, 0, 255], [30, 0, 255], [50, 100, 255], [70, 100, 255]].concat();
    assert_eq!(shrink(&square, 2, 2, 1, 1).unwrap(), [40, 50, 255]);
    assert_eq!(
        shrink(&square, 2, 2, 1, 2).unwrap(),
        [20, 0, 255, 60, 100, 255]
    );
    // the same size is the same picture
    assert_eq!(shrink(&square, 2, 2, 2, 2).unwrap(), square);
    // a picture of one value keeps it at any size
    let flat = grey(&[77; 3200 * 3]);
    let narrow = shrink(&flat, 3200, 3, 2048, 2).unwrap();
    assert_eq!(narrow.len(), 2048 * 2 * 3);
    assert!(narrow.iter().all(|v| *v == 77));
}

#[test]
fn numbers_that_are_of_no_smaller_picture_give_nothing() {
    let row = grey(&[1, 2, 3, 4]);
    // a size of no point, a greater one, and bytes of another picture
    assert_eq!(shrink(&row, 4, 1, 0, 1), None);
    assert_eq!(shrink(&row, 4, 1, 4, 0), None);
    assert_eq!(shrink(&row, 4, 1, 5, 1), None);
    assert_eq!(shrink(&row, 4, 1, 4, 2), None);
    assert_eq!(shrink(&row, 2, 1, 1, 1), None);
    assert_eq!(shrink(&row, usize::MAX, 2, 1, 1), None);
}

#[test]
fn the_longer_side_is_made_shorter_by_the_square_of_what_is_too_much() {
    // a picture of 3200 by 32 points is 80 tokens of a model whose
    // patches are 32 points a side, where 64 were asked for: 2048
    // points are 64 patches
    assert_eq!(shorter(3200, 80, 64), Some(2048));
    // by a point at least, and never to nothing
    assert_eq!(shorter(100, 65, 64), Some(96));
    assert_eq!(shorter(100, 101, 100), Some(98));
    assert_eq!(shorter(3, 1000, 1), Some(1));
    assert_eq!(shorter(2, 3, 2), Some(1));
    assert_eq!(shorter(u32::MAX, usize::MAX, 4096), Some(1));
    assert_eq!(shorter(u32::MAX, 4097, 4096), Some(4292870910));
    // a side of one point is made no shorter
    assert_eq!(shorter(1, 80, 64), None);
    assert_eq!(shorter(0, 80, 64), None);
    assert_eq!(shorter(100, 0, 64), None);
}

/// With a model of images: `AILDB_TEST_MODEL=FILE
/// AILDB_TEST_PROJECTOR=FILE cargo test -- --ignored`, on the
/// processor. A picture of 3200 by 32 points, and the same one
/// upright, is more tokens than 64 as llama.cpp makes it smaller,
/// since it keeps the shorter side at one row of patches: the engine
/// counts the tokens of the picture before the model has them and
/// gives it no more than were asked for. The vectors of two pictures
/// say nothing of it, so the tokens are counted
/// (`Llama::tokens_of_image`). Without the projector it does
/// nothing, so that `make test-model` of a model of texts passes.
#[cfg(feature = "llama")]
#[test]
#[ignore = "needs a model of images and its projector, named by AILDB_TEST_MODEL and AILDB_TEST_PROJECTOR"]
fn a_picture_is_no_more_tokens_of_a_model_than_were_asked_for() {
    use aildb::embed::llama::Llama;
    use aildb::embed::{Embedder, Options};
    let model = std::env::var("AILDB_TEST_MODEL").expect("AILDB_TEST_MODEL names no model file");
    let Ok(projector) = std::env::var("AILDB_TEST_PROJECTOR") else {
        return;
    };
    let stripes = |along: u32, across: u32| {
        let on = (along / 100).is_multiple_of(2);
        match (on, across < 16) {
            (true, true) => [220, 20, 20],
            (true, false) => [20, 40, 220],
            (false, _) => [255, 255, 255],
        }
    };
    let wide = common::png_file(3200, 32, stripes);
    let tall = common::png_file(32, 3200, |x, y| stripes(y, x));
    let square = common::png_file(256, 256, |x, y| stripes(x * 4, y / 8));
    let load = |tokens: Option<u32>| {
        let options = Options {
            device: Some("cpu".into()),
            projector: Some(projector.clone().into()),
            image_tokens: tokens,
            ..Default::default()
        };
        Llama::load(std::path::Path::new(&model), &options).unwrap()
    };
    let mut engine = load(Some(64));
    let counted = [
        engine.tokens_of_image(&wide).unwrap(),
        engine.tokens_of_image(&tall).unwrap(),
        engine.tokens_of_image(&square).unwrap(),
    ];
    println!("of 64: a picture of 3200 by 32, of 32 by 3200 and of 256 by 256: {counted:?}");
    // none is more than was asked for, and the two that were made
    // shorter are not made much fewer tokens than they may be
    assert!(counted.iter().all(|n| *n <= 64), "{counted:?}");
    assert!(counted[0] > 48 && counted[1] > 48, "{counted:?}");
    assert_eq!(counted[0], counted[1]);
    // and each is embedded
    let vectors = engine.embed_images(&[&wide, &tall, &square]).unwrap();
    assert_eq!(vectors.len(), 3);
    for v in &vectors {
        assert_eq!(v.len(), engine.dimension());
        assert!(v.iter().all(|x| x.is_finite()));
    }
    assert_ne!(vectors[0], vectors[1]);
    drop(engine);
    // the number of an engine that was asked for none, 576, and a
    // picture long enough for it
    let mut engine = load(None);
    let wide = common::png_file(24000, 32, stripes);
    let tall = common::png_file(32, 24000, |x, y| stripes(y, x));
    let counted = [
        engine.tokens_of_image(&wide).unwrap(),
        engine.tokens_of_image(&tall).unwrap(),
        engine.tokens_of_image(&square).unwrap(),
    ];
    println!("of 576: a picture of 24000 by 32, of 32 by 24000 and of 256 by 256: {counted:?}");
    assert!(counted.iter().all(|n| *n <= 576), "{counted:?}");
    assert!(counted[0] > 432 && counted[1] > 432, "{counted:?}");
    // a picture of fewer points than the number is as it was
    assert_eq!(counted[2], 64);
}
