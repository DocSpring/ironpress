//! JavaScript-facing WebAssembly API.

use std::any::Any;
use std::cell::RefCell;
use std::sync::Once;

use wasm_bindgen::prelude::*;

use crate::{FontPack, FontPackKind, HtmlConverter, Margin, PageSize};

thread_local! {
    static LAST_PANIC: RefCell<Option<String>> = const { RefCell::new(None) };
}

static PANIC_HOOK: Once = Once::new();

/// Keeps each panic's report for `lastPanic`. WebAssembly has nowhere to print a panic, and a panic ends in the same
/// `unreachable` trap as running out of memory, so without it the host can't tell them apart.
fn install_panic_hook() {
    PANIC_HOOK.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            let location = info
                .location()
                .map(|location| (location.file(), location.line(), location.column()));
            let report = panic_report(location, info.payload());
            LAST_PANIC.with(|last| {
                if let Ok(mut last) = last.try_borrow_mut() {
                    *last = Some(report);
                }
            });
        }));
    });
}

/// Where the panic happened, and its message when it's a literal (`panic!("...")`, `unwrap()` on `None`). A formatted
/// message (`panic!("{x}")`, `unwrap()` or `expect("...")` on an error, an index out of bounds) is left out: it can hold
/// the document's text, which the host may send to its error tracker.
fn panic_report(location: Option<(&str, u32, u32)>, payload: &(dyn Any + Send)) -> String {
    let at = location.map_or_else(
        || "an unknown location".to_owned(),
        |(file, line, column)| format!("{file}:{line}:{column}"),
    );
    match payload.downcast_ref::<&'static str>() {
        Some(message) => format!("panicked at {at}: {message}"),
        None => format!("panicked at {at} (formatted message left out)"),
    }
}

/// The report of the last panic in this module, or `undefined` if nothing has panicked: where it happened, and its
/// message when it's a literal. A panic stops the module, so call it after a conversion throws a
/// `WebAssembly.RuntimeError`. `undefined` then means it wasn't a panic: most likely the module ran out of memory.
#[wasm_bindgen(js_name = lastPanic)]
pub fn last_panic() -> Option<String> {
    LAST_PANIC.with(|last| last.borrow().clone())
}

/// Reusable WebAssembly converter for browser and Node.js hosts.
#[wasm_bindgen(js_name = HtmlConverter)]
pub struct WasmHtmlConverter {
    converter: HtmlConverter,
}

impl WasmHtmlConverter {
    fn update(&mut self, configure: impl FnOnce(HtmlConverter) -> HtmlConverter) {
        self.converter = configure(std::mem::take(&mut self.converter));
    }

    fn pdf_bytes(
        result: Result<Vec<u8>, crate::IronpressError>,
    ) -> Result<js_sys::Uint8Array, JsError> {
        let bytes = result.map_err(|error| JsError::new(&error.to_string()))?;
        Ok(js_sys::Uint8Array::from(bytes.as_slice()))
    }
}

#[wasm_bindgen(js_class = "HtmlConverter")]
impl WasmHtmlConverter {
    /// Create a converter with the safe defaults from the Rust API.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        install_panic_hook();
        Self {
            converter: HtmlConverter::new(),
        }
    }

    /// Set a named page size: A4, Letter, or Legal.
    #[wasm_bindgen(js_name = pageSize)]
    pub fn page_size(&mut self, name: &str) -> Result<(), JsError> {
        let size = match name.to_ascii_lowercase().as_str() {
            "a4" => PageSize::A4,
            "letter" => PageSize::LETTER,
            "legal" => PageSize::LEGAL,
            _ => return Err(JsError::new(&format!("unknown page size `{name}`"))),
        };
        self.update(|converter| converter.page_size(size));
        Ok(())
    }

    /// Set a custom page size in points.
    #[wasm_bindgen(js_name = pageSizeCustom)]
    pub fn page_size_custom(&mut self, width: f32, height: f32) {
        self.update(|converter| converter.page_size(PageSize::new(width, height)));
    }

    /// Set one margin value for every side, in points.
    pub fn margin(&mut self, points: f32) {
        self.update(|converter| converter.margin(Margin::uniform(points)));
    }

    /// Set top, right, bottom, and left margins in points.
    #[wasm_bindgen(js_name = marginSides)]
    pub fn margin_sides(&mut self, top: f32, right: f32, bottom: f32, left: f32) {
        self.update(|converter| converter.margin(Margin::new(top, right, bottom, left)));
    }

    /// Enable or disable PDF content-stream compression.
    pub fn compress(&mut self, enabled: bool) {
        self.update(|converter| converter.compress(enabled));
    }

    /// Set JPEG quality from 0 to 100.
    #[wasm_bindgen(js_name = jpegQuality)]
    pub fn jpeg_quality(&mut self, quality: u8) {
        self.update(|converter| converter.jpeg_quality(quality));
    }

    /// Enable or disable source-image downscaling.
    #[wasm_bindgen(js_name = autoResizeImages)]
    pub fn auto_resize_images(&mut self, enabled: bool) {
        self.update(|converter| converter.auto_resize_images(enabled));
    }

    /// Set the source-image target DPI.
    #[wasm_bindgen(js_name = imageDpi)]
    pub fn image_dpi(&mut self, dpi: f32) {
        self.update(|converter| converter.image_dpi(dpi));
    }

    /// Set the CSS filter rasterization DPI.
    #[wasm_bindgen(js_name = filterDpi)]
    pub fn filter_dpi(&mut self, dpi: f32) {
        self.update(|converter| converter.filter_dpi(dpi));
    }

    /// Set the CSS mask rasterization DPI.
    #[wasm_bindgen(js_name = maskDpi)]
    pub fn mask_dpi(&mut self, dpi: f32) {
        self.update(|converter| converter.mask_dpi(dpi));
    }

    /// Set the flattened-background rasterization DPI.
    #[wasm_bindgen(js_name = backgroundRasterDpi)]
    pub fn background_raster_dpi(&mut self, dpi: f32) {
        self.update(|converter| converter.background_raster_dpi(dpi));
    }

    /// Enable or disable conservative image occlusion culling.
    #[wasm_bindgen(js_name = occlusionCull)]
    pub fn occlusion_cull(&mut self, enabled: bool) {
        self.update(|converter| converter.occlusion_cull(enabled));
    }

    /// Enable or disable fillable AcroForm fields for form controls.
    #[wasm_bindgen(js_name = pdfForms)]
    pub fn pdf_forms(&mut self, enabled: bool) {
        self.update(|converter| converter.pdf_forms(enabled));
    }

    /// How deeply elements may nest (default 31); a document that nests deeper fails. Each
    /// level takes stack: this package's 8 MiB stack (`.cargo/config.toml`) is enough for about 130 levels of flex
    /// containers, the deepest-stacked layout.
    #[wasm_bindgen(js_name = maxNestingDepth)]
    pub fn max_nesting_depth(&mut self, levels: usize) {
        self.update(|converter| converter.max_nesting_depth(levels));
    }

    /// Enable or disable HTML sanitization.
    pub fn sanitize(&mut self, enabled: bool) {
        self.update(|converter| converter.sanitize(enabled));
    }

    /// Register one custom TrueType font.
    #[wasm_bindgen(js_name = addFont)]
    pub fn add_font(&mut self, name: &str, bytes: &[u8]) {
        self.update(|converter| converter.add_font(name, bytes.to_vec()));
    }

    /// Parse and install one downloaded fallback-font pack.
    #[wasm_bindgen(js_name = addFontPack)]
    pub fn add_font_pack(&mut self, kind: &str, bytes: &[u8]) -> Result<(), JsError> {
        let kind = kind
            .parse::<FontPackKind>()
            .map_err(|error| JsError::new(&error.to_string()))?;
        let pack = FontPack::parse(kind, bytes.to_vec())
            .map_err(|error| JsError::new(&error.to_string()))?;
        self.update(|converter| converter.add_font_pack(pack));
        Ok(())
    }

    /// Set the text rendered in the top page margin.
    pub fn header(&mut self, text: &str) {
        self.update(|converter| converter.header(text));
    }

    /// Set an HTML fragment rendered in the top margin of every page.
    #[wasm_bindgen(js_name = headerHtml)]
    pub fn header_html(&mut self, html: &str) {
        self.update(|converter| converter.header_html(html));
    }

    /// Set footer text, with optional `{page}` and `{pages}` placeholders.
    pub fn footer(&mut self, text: &str) {
        self.update(|converter| converter.footer(text));
    }

    /// Set an HTML fragment rendered in the bottom margin of every page.
    #[wasm_bindgen(js_name = footerHtml)]
    pub fn footer_html(&mut self, html: &str) {
        self.update(|converter| converter.footer_html(html));
    }

    /// Convert HTML with this converter's settings.
    #[wasm_bindgen(js_name = htmlToPdf)]
    pub fn html_to_pdf(&self, html: &str) -> Result<js_sys::Uint8Array, JsError> {
        Self::pdf_bytes(self.converter.convert(html))
    }

    /// Convert Markdown with this converter's settings.
    #[wasm_bindgen(js_name = markdownToPdf)]
    pub fn markdown_to_pdf(&self, markdown: &str) -> Result<js_sys::Uint8Array, JsError> {
        Self::pdf_bytes(self.converter.convert_markdown(markdown))
    }
}

impl Default for WasmHtmlConverter {
    fn default() -> Self {
        Self::new()
    }
}

/// Convert HTML to PDF bytes with default settings.
#[wasm_bindgen(js_name = htmlToPdf)]
pub fn html_to_pdf(html: &str) -> Result<js_sys::Uint8Array, JsError> {
    WasmHtmlConverter::pdf_bytes(crate::html_to_pdf(html))
}

/// Convert Markdown to PDF bytes with default settings.
#[wasm_bindgen(js_name = markdownToPdf)]
pub fn markdown_to_pdf(markdown: &str) -> Result<js_sys::Uint8Array, JsError> {
    WasmHtmlConverter::pdf_bytes(crate::markdown_to_pdf(markdown))
}

/// Convert HTML with custom page dimensions and margins, in points.
#[wasm_bindgen(js_name = htmlToPdfCustom)]
pub fn html_to_pdf_custom(
    html: &str,
    page_width: f32,
    page_height: f32,
    margin_top: f32,
    margin_right: f32,
    margin_bottom: f32,
    margin_left: f32,
) -> Result<js_sys::Uint8Array, JsError> {
    let converter = HtmlConverter::new()
        .page_size(PageSize::new(page_width, page_height))
        .margin(Margin::new(
            margin_top,
            margin_right,
            margin_bottom,
            margin_left,
        ));
    WasmHtmlConverter::pdf_bytes(converter.convert(html))
}

#[cfg(test)]
mod tests {
    use super::panic_report;

    #[test]
    fn a_literal_message_is_kept_with_its_location() {
        let payload: Box<dyn std::any::Any + Send> = Box::new("index past the end");
        assert_eq!(
            panic_report(Some(("src/layout/table.rs", 12, 5)), payload.as_ref()),
            "panicked at src/layout/table.rs:12:5: index past the end"
        );
    }

    #[test]
    fn a_formatted_message_is_left_out() {
        let payload: Box<dyn std::any::Any + Send> =
            Box::new(format!("no text drawn for {}", "Jane Doe"));
        let report = panic_report(Some(("src/lib.rs", 1, 2)), payload.as_ref());
        assert_eq!(
            report,
            "panicked at src/lib.rs:1:2 (formatted message left out)"
        );
        assert!(!report.contains("Jane"));
    }

    #[test]
    fn a_panic_without_a_location_says_so() {
        let payload: Box<dyn std::any::Any + Send> = Box::new("boom");
        assert_eq!(
            panic_report(None, payload.as_ref()),
            "panicked at an unknown location: boom"
        );
    }
}
