//! OCR with Apple Vision (`VNRecognizeTextRequest`, accurate level): offline and built in, so
//! every language is available and nothing is downloaded (`MACOS.md` §2).
use featherclip_core::history;
use featherclip_desktop::OcrLanguage;
use objc2::{AllocAnyThread, rc::autoreleasepool};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSString};
use objc2_vision::{
    VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel,
};

/// Vision's name for a FeatherClip OCR language (Tesseract codes in the shared list).
pub fn vision_language(language: &OcrLanguage) -> Option<&'static str> {
    Some(match language.code {
        "eng" => "en-US",
        "por" => "pt-BR",
        "spa" => "es-ES",
        "fra" => "fr-FR",
        "rus" => "ru-RU",
        "chi_sim" => "zh-Hans",
        _ => return None,
    })
}

pub fn recognize(png: &[u8], languages: &[&OcrLanguage]) -> history::Result<String> {
    read(png, languages, false)
}

/// For "Copy text" when the first pass found nothing: small images are enlarged, text down
/// to a few pixels high is read, and Vision may detect the language itself.
pub fn recognize_thorough(png: &[u8], languages: &[&OcrLanguage]) -> history::Result<String> {
    let enlarged = enlarge(png);
    read(enlarged.as_deref().unwrap_or(png), languages, true)
}

/// Twice the size, for images under 2000 pixels on their longer side.
fn enlarge(png: &[u8]) -> Option<Vec<u8>> {
    let image = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?;
    if image.width().max(image.height()) >= 2000 {
        return None;
    }
    let larger = image.resize(image.width() * 2, image.height() * 2, image::imageops::FilterType::CatmullRom);
    let mut bytes = Vec::new();
    larger.write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).ok()?;
    Some(bytes)
}

fn read(png: &[u8], languages: &[&OcrLanguage], thorough: bool) -> history::Result<String> {
    autoreleasepool(|_| {
        let request = VNRecognizeTextRequest::new();
        request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
        request.setUsesLanguageCorrection(true);
        if thorough {
            request.setMinimumTextHeight(0.);
            request.setAutomaticallyDetectsLanguage(true);
        }
        let names: Vec<_> =
            languages.iter().filter_map(|language| vision_language(language)).map(NSString::from_str).collect();
        if !names.is_empty() {
            let names = NSArray::from_retained_slice(&names);
            request.setRecognitionLanguages(&names);
        }
        let data = NSData::with_bytes(png);
        let handler =
            VNImageRequestHandler::initWithData_options(VNImageRequestHandler::alloc(), &data, &NSDictionary::new());
        let requests: objc2::rc::Retained<NSArray<VNRequest>> =
            NSArray::from_slice(&[&**request as &VNRequest]);
        handler.performRequests_error(&requests)
            .map_err(|error| format!("Text recognition failed: {}", error.localizedDescription()))?;
        let lines: Vec<String> = request.results()
            .map(|results| {
                results
                    .iter()
                    .filter_map(|observation| observation.topCandidates(1).firstObject())
                    .map(|candidate| candidate.string().to_string())
                    .collect()
            })
            .unwrap_or_default();
        Ok(lines.join("\n"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A white PNG with black text drawn by AppKit.
    #[allow(deprecated)]
    fn picture(text: &str, size: f64, width: f64, height: f64) -> Vec<u8> {
        use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSColor, NSFont, NSImage, NSStringDrawing};
        use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize};
        let image = NSImage::initWithSize(NSImage::alloc(), NSSize::new(width, height));
        image.lockFocus();
        NSColor::whiteColor().setFill();
        objc2_app_kit::NSRectFill(NSRect::new(NSPoint::new(0., 0.), NSSize::new(width, height)));
        let attributes = NSDictionary::from_slices(
            &[unsafe { objc2_app_kit::NSFontAttributeName }],
            &[&*NSFont::systemFontOfSize(size) as &objc2::runtime::AnyObject],
        );
        unsafe { NSString::from_str(text).drawAtPoint_withAttributes(NSPoint::new(2., 2.), Some(&attributes)) };
        image.unlockFocus();
        let tiff = image.TIFFRepresentation().unwrap();
        let bitmap = NSBitmapImageRep::imageRepWithData(&tiff).unwrap();
        let png = unsafe { bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }.unwrap();
        png.to_vec()
    }

    /// Slow (Vision loads its models, about 25 s): `cargo test -p featherclip-macos -- --ignored`.
    #[test]
    #[ignore]
    fn reads_text_and_tiny_text_when_thorough() {
        let english = featherclip_core::ocr_languages::LANGUAGES.iter().find(|l| l.code == "eng").unwrap();
        let big = picture("FeatherClip check 4721", 30., 420., 50.);
        assert!(recognize(&big, &[english]).unwrap().contains("4721"));
        let tiny = picture("tiny words 58", 7., 70., 12.);
        let thorough = recognize_thorough(&tiny, &[english]).unwrap();
        assert!(thorough.contains("58"), "{thorough:?}");
    }
}
