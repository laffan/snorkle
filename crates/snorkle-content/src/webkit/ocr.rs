//! SECURITY-REVIEW: text in the Notebook's clips (owner request 2026-11-16),
//! so search finds words shown in a picture: Apple's Vision text
//! recognition (`VNRecognizeTextRequest`), on the device, over a JPEG the
//! app drew itself from its own web view (never page image bytes). No
//! network. The text is only stored with the clip (not shown) and cleaned
//! and capped by the caller.
//!
//! Vision has no binding in the dependency graph, so its classes are found
//! by name and called through `msg_send!`; an Objective-C exception is
//! caught and treated as "no text". Selectors as documented in
//! `Vision/VNRequest.h`, `VNRecognizeTextRequest.h`,
//! `VNRequestHandler.h` and `VNObservation.h` (iOS 13, macOS 10.15).
//!
//! Since 2026-12-31 each word's place in the picture is read too
//! (`VNRecognizedText boundingBoxForRange:error:`), for the search to mark
//! it: fractions of the picture, from its bottom left.

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSError, NSRange, NSRect, NSString};
use snorkle_core::notebook::{Word, MAX_WORDS};

#[link(name = "Vision", kind = "framework")]
extern "C" {}

/// `VNRequestTextRecognitionLevelAccurate`.
const LEVEL_ACCURATE: isize = 0;
/// Largest picture read, in bytes.
const MAX_JPEG: usize = 4 * 1024 * 1024;

/// What was read: the lines, top to bottom, and where each word is.
#[derive(Clone, Debug, Default)]
pub struct Read {
    pub text: String,
    pub words: Vec<Word>,
}

/// The words of a recognized line (`VNRecognizedText`) and their boxes. A
/// range is counted in UTF-16 units, as `NSString`s are.
unsafe fn line_words(best: &AnyObject, line: &str, out: &mut Vec<Word>) {
    let mut at = 0;
    for piece in line.split_inclusive(char::is_whitespace) {
        let len = piece.encode_utf16().count();
        let word = piece.trim();
        if !word.is_empty() && out.len() < MAX_WORDS {
            let range = NSRange::new(at, word.encode_utf16().count());
            let mut error: *mut NSError = std::ptr::null_mut();
            let found: Option<Retained<AnyObject>> =
                msg_send![best, boundingBoxForRange: range, error: &mut error];
            if let Some(found) = found {
                let b: NSRect = msg_send![&*found, boundingBox];
                out.extend(Word::from_fractions(b.origin.x, b.origin.y, b.size.width, b.size.height, word));
            }
        }
        at += len;
    }
}

/// The lines of text Vision reads in `jpeg`, top to bottom, at most
/// `max_chars`, and their words' places; `None` when there are none or
/// recognition is unavailable.
/// Synchronous (Vision's `performRequests:error:`): call it off the main
/// thread.
pub fn recognize_text(jpeg: &[u8], max_chars: usize) -> Option<Read> {
    if jpeg.is_empty() || jpeg.len() > MAX_JPEG {
        return None;
    }
    let request_class = AnyClass::get(c"VNRecognizeTextRequest")?;
    let handler_class = AnyClass::get(c"VNImageRequestHandler")?;
    // Its own autorelease pool: this runs on a plain thread.
    let (lines, words) = objc2::rc::autoreleasepool(|_| {
        objc2::exception::catch(std::panic::AssertUnwindSafe(|| unsafe {
            let request: Retained<AnyObject> = msg_send![request_class, new];
            let _: () = msg_send![&*request, setRecognitionLevel: LEVEL_ACCURATE];
            let _: () = msg_send![&*request, setUsesLanguageCorrection: Bool::YES];
            let data = NSData::with_bytes(jpeg);
            let options = NSDictionary::<NSString, AnyObject>::new();
            let handler: Option<Retained<AnyObject>> =
                msg_send![msg_send![handler_class, alloc], initWithData: &*data, options: &*options];
            let handler = handler?;
            let requests = NSArray::from_slice(&[&*request]);
            let mut error: *mut NSError = std::ptr::null_mut();
            let ok: Bool = msg_send![&*handler, performRequests: &*requests, error: &mut error];
            if !ok.as_bool() {
                return None;
            }
            let results: Option<Retained<NSArray<AnyObject>>> = msg_send![&*request, results];
            let mut lines = Vec::new();
            let mut words = Vec::new();
            for observation in results?.iter() {
                let candidates: Option<Retained<NSArray<AnyObject>>> = msg_send![&*observation, topCandidates: 1usize];
                let Some(best) = candidates.and_then(|c| c.firstObject()) else { continue };
                let text: Option<Retained<NSString>> = msg_send![&*best, string];
                if let Some(t) = text {
                    let line = t.to_string();
                    line_words(&best, &line, &mut words);
                    lines.push(line);
                }
            }
            Some((lines, words))
        }))
    })
    .ok()
    .flatten()?;
    let text: String = lines.join("\n").chars().take(max_chars).collect();
    (!text.trim().is_empty()).then_some(Read { text, words })
}
