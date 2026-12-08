//! Picture books (comics, manga, picture e-books) as PDF or fixed-layout
//! EPUB, and the small XML reader and writer they and the icon packs share.

mod pictures;
pub mod xml;

pub use pictures::{PictureBook, picture_epub, picture_pdf};
