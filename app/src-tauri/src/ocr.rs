//! Reads the text in photos with Windows' own recognition, on this PC.

#[cfg(windows)]
mod imp {
    use windows::core::Result;
    use windows::Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapTransform, ColorManagementMode,
        ExifOrientationMode,
    };
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

    pub struct Reader(OcrEngine);

    impl Reader {
        /// None when Windows has no recognition for the user's languages.
        pub fn new() -> Option<Reader> {
            OcrEngine::TryCreateFromUserProfileLanguages().ok().map(Reader)
        }

        pub fn read(&self, image: &[u8]) -> Result<String> {
            let stream = InMemoryRandomAccessStream::new()?;
            let writer = DataWriter::CreateDataWriter(&stream)?;
            writer.WriteBytes(image)?;
            writer.StoreAsync()?.join()?;
            writer.DetachStream()?;
            stream.Seek(0)?;
            let photo = BitmapDecoder::CreateAsync(&stream)?.join()?;
            // Screen text is small: twice the size reads better, up to the
            // largest picture Windows accepts.
            let (w, h) = (photo.PixelWidth()?.max(1), photo.PixelHeight()?.max(1));
            let scale = (OcrEngine::MaxImageDimension()? as f64 / w.max(h) as f64).min(2.0);
            let size = BitmapTransform::new()?;
            size.SetScaledWidth(((w as f64 * scale) as u32).max(1))?;
            size.SetScaledHeight(((h as f64 * scale) as u32).max(1))?;
            size.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
            let bitmap = photo
                .GetSoftwareBitmapTransformedAsync(
                    BitmapPixelFormat::Bgra8,
                    BitmapAlphaMode::Premultiplied,
                    &size,
                    ExifOrientationMode::RespectExifOrientation,
                    ColorManagementMode::DoNotColorManage,
                )?
                .join()?;
            let mut lines = Vec::new();
            for line in self.0.RecognizeAsync(&bitmap)?.join()?.Lines()? {
                lines.push(line.Text()?.to_string_lossy());
            }
            Ok(lines.join("\n"))
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub struct Reader;
    impl Reader {
        pub fn new() -> Option<Reader> {
            None
        }
        pub fn read(&self, _image: &[u8]) -> Result<String, String> {
            Ok(String::new())
        }
    }
}

pub use imp::Reader;
