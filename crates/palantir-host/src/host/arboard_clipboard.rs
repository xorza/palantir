//! [`ArboardClipboard`]: the OS clipboard, through `arboard`.

use glam::UVec2;
use palantir_core::ClipboardError;
use palantir_core::parts::{Content, SystemClipboard};
use palantir_core::{Image, ImageDataError};
use std::borrow::Cow;
use std::error::Error;
use std::fmt;

pub(super) struct ArboardClipboard(arboard::Clipboard);

impl fmt::Debug for ArboardClipboard {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ArboardClipboard")
            .finish_non_exhaustive()
    }
}

impl ArboardClipboard {
    /// `None` where the system has no clipboard to open, whose cause is logged.
    pub(super) fn open() -> Option<Self> {
        arboard::Clipboard::new()
            .inspect_err(|cause| {
                log::warn!("no system clipboard, so copies stay in this process: {cause}");
            })
            .ok()
            .map(Self)
    }
}

impl SystemClipboard for ArboardClipboard {
    fn text(&mut self) -> Result<String, ClipboardError> {
        text_or_empty(self.0.get_text())
    }

    /// arboard answers `ContentNotAvailable` for a clipboard with no image, which reads as none.
    fn image(&mut self) -> Result<Option<Image>, ClipboardError> {
        let data = match self.0.get_image() {
            Ok(data) => data,
            Err(arboard::Error::ContentNotAvailable) => return Ok(None),
            Err(_) => return Err(ClipboardError),
        };
        let (Ok(w), Ok(h)) = (u32::try_from(data.width), u32::try_from(data.height)) else {
            return Err(ClipboardError);
        };
        image_or_none(Image::from_srgba8(
            UVec2::new(w, h),
            data.bytes.into_owned(),
        ))
    }

    fn write(&mut self, content: Content<'_>) -> Result<(), Box<dyn Error>> {
        let written = match content {
            Content::Text(text) => self.0.set_text(text),
            Content::Image(image) => self.0.set_image(arboard::ImageData {
                width: image.size().x as usize,
                height: image.size().y as usize,
                bytes: Cow::Borrowed(image.as_srgba8()),
            }),
        };
        Ok(written?)
    }
}

/// arboard reports an empty clipboard and one with no text as `ContentNotAvailable`; both mean
/// nothing to paste.
fn text_or_empty(read: Result<String, arboard::Error>) -> Result<String, ClipboardError> {
    match read {
        Ok(text) => Ok(text),
        Err(arboard::Error::ContentNotAvailable) => Ok(String::new()),
        Err(_) => Err(ClipboardError),
    }
}

/// An image the system clipboard handed over, `None` for one with no texel.
fn image_or_none(image: Result<Image, ImageDataError>) -> Result<Option<Image>, ClipboardError> {
    match image {
        Ok(image) => Ok(Some(image)),
        Err(ImageDataError::ZeroSize { .. }) => Ok(None),
        Err(ImageDataError::LengthOverflow { .. } | ImageDataError::LengthMismatch { .. }) => {
            Err(ClipboardError)
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::host::arboard_clipboard;
    use glam::UVec2;
    use palantir_core::ClipboardError;
    use palantir_core::Image;

    #[test]
    fn a_read_without_text_answers_empty() {
        let cases = [
            (Ok(String::from("text")), Ok(String::from("text"))),
            (Err(arboard::Error::ContentNotAvailable), Ok(String::new())),
            (Err(arboard::Error::ClipboardOccupied), Err(ClipboardError)),
            (
                Err(arboard::Error::ClipboardNotSupported),
                Err(ClipboardError),
            ),
        ];
        for (read, expected) in cases {
            assert_eq!(arboard_clipboard::text_or_empty(read), expected);
        }
    }

    /// One texel is 4 bytes: an image of them reads as itself, one of no texel as none, and one a
    /// byte short of its size as an error.
    #[test]
    fn an_image_without_a_texel_reads_as_none() {
        let read = |size: UVec2, len: usize| {
            arboard_clipboard::image_or_none(Image::from_srgba8(size, vec![7; len]))
        };
        let texel = Image::from_srgba8(UVec2::ONE, vec![7; 4]).unwrap();
        assert_eq!(read(UVec2::ONE, 4), Ok(Some(texel)));
        assert_eq!(read(UVec2::new(0, 1), 0), Ok(None));
        assert_eq!(read(UVec2::ONE, 3), Err(ClipboardError));
    }
}
