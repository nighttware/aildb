//! The engine of the tests as a program that depends on aildb makes
//! it for tests of its own: `Fake::new` takes the dimension and
//! whether the engine embeds images (`docs/install.md`). The file is
//! compiled with the feature `fake-embedder`.
#![cfg(feature = "fake-embedder")]

use aildb::embed::fake::Fake;
use aildb::embed::{Embedder, Kind};

#[test]
fn the_engine_of_texts_and_the_one_that_embeds_images_too() {
    // a picture, as the tests write one: a word after its head
    let picture: &[u8] = b"\x89PNG\r\n\x1a\n zebra ";

    // `false` is the engine of texts, which is all there was before
    // the second argument
    let mut texts = Fake::new("32", false).unwrap();
    assert_eq!((texts.dimension(), texts.images()), (32, false));
    let of_text = texts.embed(&["zebra"], Kind::Document).unwrap();
    assert_eq!(of_text[0].len(), 32);
    assert_eq!(texts.embed_images(&[picture]).unwrap_err().status(), 7);

    // `true` embeds a picture too, as the text of the words that
    // its bytes have, those of its head among them
    let mut images = Fake::new("32", true).unwrap();
    assert!(images.images());
    assert_eq!(images.embed(&["zebra"], Kind::Document).unwrap(), of_text);
    assert_eq!(
        images.embed_images(&[picture]).unwrap(),
        images.embed(&["PNG zebra"], Kind::Document).unwrap()
    );

    // of the words of an image it embeds the first, as many as the
    // most tokens of an image, which are 576 if nothing else is said
    assert_eq!(images.image_tokens(), 576);
    let mut one = Fake::new("32", true).unwrap().with_image_tokens(1);
    assert_eq!(one.image_tokens(), 1);
    assert_eq!(
        one.embed_images(&[picture]).unwrap(),
        one.embed(&["PNG"], Kind::Document).unwrap()
    );

    // what is no dimension is refused by both
    for images in [false, true] {
        assert_eq!(Fake::new("0", images).err().map(|e| e.status()), Some(7));
    }
}
