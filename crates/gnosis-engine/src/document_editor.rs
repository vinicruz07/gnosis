//! Editor de documento contínuo estilo Word compatível com hardware legado (CPU/Software).
//!
//! Usa `parley::PlainEditor` para edição contínua (cursor, seleção, teclado) combinado com
//! `parley::RangedBuilder` (`rich_layout`) para formatação rica estilo Word/Obsidian Live Preview
//! (títulos H1–H3 maiores, negrito, itálico, código monospace, wikilinks, citações e callouts),
//! rasterizando apenas a viewport visível via `swash` para `slint::SharedPixelBuffer`.

#![deny(unsafe_code)]

use parley::editing::{Cursor, PlainEditor};
use parley::layout::PositionedLayoutItem;
use parley::style::{FontStyle, FontWeight, GenericFamily, StyleProperty};
use parley::{Alignment, AlignmentOptions, FontContext, Layout, LayoutContext};
use swash::scale::image::Content as SwashContent;
use swash::scale::{Render, ScaleContext, Source, StrikeWith};
use swash::zeno::Format;
use swash::FontRef;

/// Resultado do processamento de uma tecla no `DocumentEditor`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentKeyOutcome {
    /// Texto foi modificado (exige re-render e auto-save).
    Modified,
    /// Apenas cursor, seleção ou rolagem mudou (exige re-render).
    CursorMoved,
    /// Usuário pressionou Ctrl+C com texto selecionado.
    Copy(String),
    /// Usuário pressionou Ctrl+X com texto selecionado.
    Cut(String),
    /// Usuário pressionou Ctrl+V.
    PasteRequested,
    /// Tecla não tratada pelo editor.
    Ignored,
}

/// Cores temáticas para renderização do documento.
#[derive(Debug, Clone, Copy)]
pub struct DocumentThemeColors {
    pub background: [u8; 4],
    pub text_primary: [u8; 4],
    pub text_muted: [u8; 4],
    pub accent: [u8; 4],
    pub selection: [u8; 4],
    pub surface: [u8; 4],
}

/// Controlador do editor contínuo de documento com formatação rica estilo Word.
pub struct DocumentEditor {
    font_cx: FontContext,
    layout_cx: LayoutContext<[u8; 4]>,
    scale_cx: ScaleContext,
    editor: PlainEditor<[u8; 4]>,
    rich_layout: Layout<[u8; 4]>,
    base_font_size: f32,
    pub scroll_y: f32,
    pub viewport_w: f32,
    pub viewport_h: f32,
    pub padding: f32,
    pub cursor_visible: bool,
    pub source_mode: bool,
    undo_stack: Vec<String>,
    redo_stack: Vec<String>,
}

impl Default for DocumentEditor {
    fn default() -> Self {
        Self::new(15.0)
    }
}

impl DocumentEditor {
    /// Cria um novo editor contínuo com tamanho de fonte base.
    pub fn new(font_size: f32) -> Self {
        let mut editor = PlainEditor::new(font_size);
        editor.set_scale(1.0);
        let styles = editor.edit_styles();
        styles.insert(StyleProperty::LineHeight(parley::LineHeight::FontSizeRelative(1.45)));

        Self {
            font_cx: FontContext::new(),
            layout_cx: LayoutContext::new(),
            scale_cx: ScaleContext::new(),
            editor,
            rich_layout: Layout::new(),
            base_font_size: font_size,
            scroll_y: 0.0,
            viewport_w: 800.0,
            viewport_h: 600.0,
            padding: 28.0,
            cursor_visible: true,
            source_mode: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    /// Define o texto completo do documento (limpa histórico de undo/redo).
    pub fn set_text(&mut self, text: &str) {
        self.editor.set_text(text);
        self.scroll_y = 0.0;
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    /// Retorna o texto atual completo do documento.
    pub fn text(&self) -> String {
        self.editor.text().chars().collect()
    }

    fn text_wrap_width(&self) -> f32 {
        (self.viewport_w - self.padding * 2.0).max(80.0)
    }

    /// Atualiza as dimensões da viewport visível e a largura de quebra de linha.
    pub fn set_viewport(&mut self, width: f32, height: f32) {
        let w = width.max(120.0);
        let h = height.max(120.0);
        self.viewport_w = w;
        self.viewport_h = h;
        let text_w = self.text_wrap_width();
        self.editor.set_width(Some(text_w));
    }

    /// Rola o documento verticalmente respeitando os limites do conteúdo.
    pub fn scroll_by(&mut self, delta_y: f32) {
        let max_scroll = (self.rich_layout.height() + self.padding * 2.0 - self.viewport_h).max(0.0);
        self.scroll_y = (self.scroll_y - delta_y).clamp(0.0, max_scroll);
    }

    /// Posiciona o cursor ao clicar com o mouse usando as coordenadas do `rich_layout`.
    pub fn handle_pointer_down(&mut self, x: f32, y: f32, shift: bool) {
        let doc_x = (x - self.padding).max(0.0);
        let doc_y = (y - self.padding + self.scroll_y).max(0.0);
        let hit = Cursor::from_point(&self.rich_layout, doc_x, doc_y);
        let byte_idx = hit.index();
        let mut drv = self.editor.driver(&mut self.font_cx, &mut self.layout_cx);
        if shift {
            drv.extend_selection_to_byte(byte_idx);
        } else {
            drv.move_to_byte(byte_idx);
        }
        self.cursor_visible = true;
    }

    /// Estende a seleção ao arrastar o mouse usando o `rich_layout`.
    pub fn handle_pointer_move(&mut self, x: f32, y: f32) {
        let doc_x = (x - self.padding).max(0.0);
        let doc_y = (y - self.padding + self.scroll_y).max(0.0);
        let hit = Cursor::from_point(&self.rich_layout, doc_x, doc_y);
        let byte_idx = hit.index();
        let mut drv = self.editor.driver(&mut self.font_cx, &mut self.layout_cx);
        drv.extend_selection_to_byte(byte_idx);
    }

    /// Retorna o texto atualmente selecionado, se houver.
    pub fn selected_text(&self) -> Option<String> {
        self.editor.selected_text().map(|s| s.to_string())
    }

    fn push_undo(&mut self) {
        let snap = self.text();
        if self.undo_stack.last().map(|s| s == &snap).unwrap_or(false) {
            return;
        }
        self.undo_stack.push(snap);
        if self.undo_stack.len() > 80 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    /// Insere texto na posição atual do cursor (substituindo seleção se houver).
    pub fn insert_text(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        self.push_undo();
        let mut drv = self.editor.driver(&mut self.font_cx, &mut self.layout_cx);
        drv.insert_or_replace_selection(s);
        self.cursor_visible = true;
        self.ensure_cursor_visible();
    }

    /// Garante que o cursor permaneça visível na viewport após digitar/navegar.
    fn ensure_cursor_visible(&mut self) {
        let cursor_rect = self
            .editor
            .raw_selection()
            .focus()
            .geometry(&self.rich_layout, 2.0);
        let cy_top = cursor_rect.y0 as f32 + self.padding;
        let cy_bot = cursor_rect.y1 as f32 + self.padding;
        if cy_top < self.scroll_y + 16.0 {
            self.scroll_y = (cy_top - 16.0).max(0.0);
        } else if cy_bot > self.scroll_y + self.viewport_h - 16.0 {
            self.scroll_y = (cy_bot - self.viewport_h + 24.0).max(0.0);
        }
    }

    /// Processa eventos de teclado vindos do `FocusScope` do Slint.
    pub fn handle_key_event(
        &mut self,
        key_text: &str,
        ctrl: bool,
        shift: bool,
        alt: bool,
    ) -> DocumentKeyOutcome {
        if alt {
            return DocumentKeyOutcome::Ignored;
        }

        self.cursor_visible = true;

        if ctrl {
            let lower = key_text.to_ascii_lowercase();
            match lower.as_str() {
                "a" => {
                    self.editor.driver(&mut self.font_cx, &mut self.layout_cx).select_all();
                    return DocumentKeyOutcome::CursorMoved;
                }
                "c" => {
                    if let Some(sel) = self.selected_text() {
                        if !sel.is_empty() {
                            return DocumentKeyOutcome::Copy(sel);
                        }
                    }
                    return DocumentKeyOutcome::Ignored;
                }
                "x" => {
                    if let Some(sel) = self.selected_text() {
                        if !sel.is_empty() {
                            self.push_undo();
                            self.editor
                                .driver(&mut self.font_cx, &mut self.layout_cx)
                                .delete_selection();
                            return DocumentKeyOutcome::Cut(sel);
                        }
                    }
                    return DocumentKeyOutcome::Ignored;
                }
                "v" => return DocumentKeyOutcome::PasteRequested,
                "z" => {
                    if let Some(prev) = self.undo_stack.pop() {
                        self.redo_stack.push(self.text());
                        self.editor.set_text(&prev);
                        return DocumentKeyOutcome::Modified;
                    }
                    return DocumentKeyOutcome::Ignored;
                }
                "y" => {
                    if let Some(next) = self.redo_stack.pop() {
                        self.undo_stack.push(self.text());
                        self.editor.set_text(&next);
                        return DocumentKeyOutcome::Modified;
                    }
                    return DocumentKeyOutcome::Ignored;
                }
                _ => {}
            }
        }

        match key_text {
            "\u{0008}" => {
                self.push_undo();
                let mut drv = self.editor.driver(&mut self.font_cx, &mut self.layout_cx);
                if ctrl {
                    drv.backdelete_word();
                } else {
                    drv.backdelete();
                }
                self.ensure_cursor_visible();
                return DocumentKeyOutcome::Modified;
            }
            "\u{007f}" => {
                self.push_undo();
                let mut drv = self.editor.driver(&mut self.font_cx, &mut self.layout_cx);
                if ctrl {
                    drv.delete_word();
                } else {
                    drv.delete();
                }
                self.ensure_cursor_visible();
                return DocumentKeyOutcome::Modified;
            }
            "\n" | "\r" => {
                self.push_undo();
                self.editor
                    .driver(&mut self.font_cx, &mut self.layout_cx)
                    .insert_or_replace_selection("\n");
                self.ensure_cursor_visible();
                return DocumentKeyOutcome::Modified;
            }
            "\t" => {
                self.push_undo();
                self.editor
                    .driver(&mut self.font_cx, &mut self.layout_cx)
                    .insert_or_replace_selection("    ");
                self.ensure_cursor_visible();
                return DocumentKeyOutcome::Modified;
            }
            "\u{f702}" => {
                let mut drv = self.editor.driver(&mut self.font_cx, &mut self.layout_cx);
                match (ctrl, shift) {
                    (true, true) => drv.select_word_left(),
                    (true, false) => drv.move_word_left(),
                    (false, true) => drv.select_left(),
                    (false, false) => drv.move_left(),
                }
                self.ensure_cursor_visible();
                return DocumentKeyOutcome::CursorMoved;
            }
            "\u{f703}" => {
                let mut drv = self.editor.driver(&mut self.font_cx, &mut self.layout_cx);
                match (ctrl, shift) {
                    (true, true) => drv.select_word_right(),
                    (true, false) => drv.move_word_right(),
                    (false, true) => drv.select_right(),
                    (false, false) => drv.move_right(),
                }
                self.ensure_cursor_visible();
                return DocumentKeyOutcome::CursorMoved;
            }
            "\u{f700}" => {
                let mut drv = self.editor.driver(&mut self.font_cx, &mut self.layout_cx);
                if shift {
                    drv.select_up();
                } else {
                    drv.move_up();
                }
                self.ensure_cursor_visible();
                return DocumentKeyOutcome::CursorMoved;
            }
            "\u{f701}" => {
                let mut drv = self.editor.driver(&mut self.font_cx, &mut self.layout_cx);
                if shift {
                    drv.select_down();
                } else {
                    drv.move_down();
                }
                self.ensure_cursor_visible();
                return DocumentKeyOutcome::CursorMoved;
            }
            "\u{f729}" => {
                let mut drv = self.editor.driver(&mut self.font_cx, &mut self.layout_cx);
                match (ctrl, shift) {
                    (true, true) => drv.select_to_text_start(),
                    (true, false) => drv.move_to_text_start(),
                    (false, true) => drv.select_to_line_start(),
                    (false, false) => drv.move_to_line_start(),
                }
                self.ensure_cursor_visible();
                return DocumentKeyOutcome::CursorMoved;
            }
            "\u{f72b}" => {
                let mut drv = self.editor.driver(&mut self.font_cx, &mut self.layout_cx);
                match (ctrl, shift) {
                    (true, true) => drv.select_to_text_end(),
                    (true, false) => drv.move_to_text_end(),
                    (false, true) => drv.select_to_line_end(),
                    (false, false) => drv.move_to_line_end(),
                }
                self.ensure_cursor_visible();
                return DocumentKeyOutcome::CursorMoved;
            }
            _ => {}
        }

        if !ctrl && !key_text.is_empty() && key_text.chars().all(|c| !c.is_control()) {
            self.push_undo();
            self.editor
                .driver(&mut self.font_cx, &mut self.layout_cx)
                .insert_or_replace_selection(key_text);
            self.ensure_cursor_visible();
            return DocumentKeyOutcome::Modified;
        }

        DocumentKeyOutcome::Ignored
    }

    /// Constrói o `rich_layout` com tamanhos mistos (H1–H3), negrito, itálico, código e wikilinks.
    fn rebuild_rich_layout(&mut self, full_text: &str, theme: DocumentThemeColors) {
        let cursor_byte = self.editor.raw_selection().focus().index();
        let text_w = self.text_wrap_width();
        let base_size = self.base_font_size;
        let muted_marker = [theme.text_muted[0], theme.text_muted[1], theme.text_muted[2], 110];

        let mut rb = self
            .layout_cx
            .ranged_builder(&mut self.font_cx, full_text, 1.0, true);
        rb.push_default(StyleProperty::FontSize(base_size));
        rb.push_default(StyleProperty::Brush(theme.text_primary));
        rb.push_default(StyleProperty::LineHeight(parley::LineHeight::FontSizeRelative(1.45)));

        if self.source_mode {
            rb.push_default(StyleProperty::FontFamily(GenericFamily::Monospace.into()));
            rb.build_into(&mut self.rich_layout, full_text);
            self.rich_layout.break_all_lines(Some(text_w));
            self.rich_layout
                .align(Alignment::Start, AlignmentOptions::default());
            return;
        }

        let mut in_code_fence = false;
        let mut offset = 0usize;

        for raw_line in full_text.split_inclusive('\n') {
            let line_start = offset;
            let line_end = offset + raw_line.len();
            offset = line_end;

            let line_no_nl = raw_line.trim_end_matches(['\r', '\n']);
            let content_end = line_start + line_no_nl.len();
            let cursor_on_line = cursor_byte >= line_start && cursor_byte <= content_end;
            let trimmed = line_no_nl.trim_start();

            if trimmed.starts_with("```") {
                in_code_fence = !in_code_fence;
                rb.push(
                    StyleProperty::FontFamily(GenericFamily::Monospace.into()),
                    line_start..content_end,
                );
                rb.push(StyleProperty::Brush(theme.text_muted), line_start..content_end);
                continue;
            }

            if in_code_fence {
                rb.push(
                    StyleProperty::FontFamily(GenericFamily::Monospace.into()),
                    line_start..content_end,
                );
                rb.push(StyleProperty::FontSize(base_size * 0.92), line_start..content_end);
                continue;
            }

            // Títulos (#, ##, ###)
            if let Some((marker_len, heading_size)) = parse_heading_prefix(line_no_nl, base_size) {
                rb.push(StyleProperty::FontSize(heading_size), line_start..content_end);
                rb.push(
                    StyleProperty::FontWeight(FontWeight::BOLD),
                    line_start..content_end,
                );
                if !cursor_on_line {
                    rb.push(
                        StyleProperty::Brush(muted_marker),
                        line_start..(line_start + marker_len),
                    );
                }
                rb.push(
                    StyleProperty::Brush(theme.accent),
                    (line_start + marker_len)..content_end,
                );
            } else if trimmed.starts_with('>') {
                rb.push(StyleProperty::FontStyle(FontStyle::Italic), line_start..content_end);
                rb.push(StyleProperty::Brush(theme.text_muted), line_start..content_end);
            }

            // Formatação inline na linha: **negrito**, *itálico*, `código`, [[wikilink]]
            apply_inline_styles(
                &mut rb,
                line_no_nl,
                line_start,
                cursor_on_line,
                theme,
                muted_marker,
                base_size,
            );
        }

        rb.build_into(&mut self.rich_layout, full_text);
        self.rich_layout.break_all_lines(Some(text_w));
        self.rich_layout
            .align(Alignment::Start, AlignmentOptions::default());
    }

    /// Rasteriza apenas a viewport visível do documento em um buffer RGBA8 (100% CPU/Software),
    /// retornando `(largura, altura)`.
    pub fn render_to_rgba8(&mut self, theme: DocumentThemeColors, out_rgba: &mut Vec<u8>) -> (u32, u32) {
        let w = (self.viewport_w.round() as u32).max(1);
        let h = (self.viewport_h.round() as u32).max(1);
        let byte_len = (w as usize).saturating_mul(h as usize).saturating_mul(4);
        out_rgba.resize(byte_len, 0);
        let pixels = out_rgba.as_mut_slice();

        for chunk in pixels.chunks_exact_mut(4) {
            chunk.copy_from_slice(&theme.background);
        }

        let full_text = self.text();
        self.rebuild_rich_layout(&full_text, theme);

        let padding = self.padding;
        let scroll_y = self.scroll_y;

        // 1. Desenha retângulos de seleção usando a geometria do rich_layout
        for (bbox, _) in self.editor.raw_selection().geometry(&self.rich_layout) {
            let x0 = (bbox.x0 as f32 + padding).round() as i32;
            let y0 = (bbox.y0 as f32 + padding - scroll_y).round() as i32;
            let x1 = (bbox.x1 as f32 + padding).round() as i32;
            let y1 = (bbox.y1 as f32 + padding - scroll_y).round() as i32;
            fill_rect_blend(pixels, w, h, x0, y0, x1 - x0, y1 - y0, theme.selection);
        }

        // 2. Desenha linhas visíveis + glifos via Swash
        let mut in_code_fence = false;
        for line in self.rich_layout.lines() {
            let metrics = line.metrics();
            let line_top = (metrics.baseline - metrics.line_height * 0.8) + padding - scroll_y;
            let line_bot = line_top + metrics.line_height;

            let range = line.text_range();
            let line_slice = full_text.get(range.start..range.end).unwrap_or("");
            let trimmed = line_slice.trim_start();
            if trimmed.starts_with("```") {
                in_code_fence = !in_code_fence;
            }

            if line_bot < 0.0 || line_top > h as f32 {
                continue;
            }

            // Decorações de bloco estilo Word/Obsidian
            if trimmed.starts_with('>') {
                fill_rect_blend(
                    pixels,
                    w,
                    h,
                    padding as i32,
                    line_top as i32,
                    (w as i32) - (padding as i32) * 2,
                    (line_bot - line_top).max(4.0) as i32,
                    [theme.surface[0], theme.surface[1], theme.surface[2], 140],
                );
                fill_rect_blend(
                    pixels,
                    w,
                    h,
                    padding as i32,
                    line_top as i32,
                    3,
                    (line_bot - line_top).max(4.0) as i32,
                    theme.accent,
                );
            } else if in_code_fence || trimmed.starts_with("```") {
                fill_rect_blend(
                    pixels,
                    w,
                    h,
                    padding as i32,
                    line_top as i32,
                    (w as i32) - (padding as i32) * 2,
                    (line_bot - line_top).max(4.0) as i32,
                    [theme.surface[0], theme.surface[1], theme.surface[2], 180],
                );
            } else if trimmed == "---" || trimmed == "***" {
                fill_rect_blend(
                    pixels,
                    w,
                    h,
                    padding as i32,
                    ((line_top + line_bot) * 0.5) as i32,
                    (w as i32) - (padding as i32) * 2,
                    1,
                    theme.text_muted,
                );
            }

            for item in line.items() {
                if let PositionedLayoutItem::GlyphRun(glyph_run) = item {
                    let run = glyph_run.run();
                    let font_data = run.font();
                    let Some(font_ref) =
                        FontRef::from_index(font_data.data.as_ref(), font_data.index as usize)
                    else {
                        continue;
                    };

                    let color = glyph_run.style().brush;
                    let mut scaler = self
                        .scale_cx
                        .builder(font_ref)
                        .size(run.font_size())
                        .normalized_coords(run.normalized_coords().iter().map(|c| c.to_bits()))
                        .build();

                    for glyph in glyph_run.positioned_glyphs() {
                        if glyph.id == 0 {
                            continue;
                        }
                        let Some(img) = Render::new(&[
                            Source::ColorOutline(0),
                            Source::ColorBitmap(StrikeWith::BestFit),
                            Source::Outline,
                        ])
                        .format(Format::Alpha)
                        .render(&mut scaler, glyph.id as u16)
                        else {
                            continue;
                        };

                        let gx = (glyph.x + padding).round() as i32 + img.placement.left;
                        let gy =
                            (glyph.y + padding - scroll_y).round() as i32 - img.placement.top;
                        let gw = img.placement.width as i32;
                        let gh = img.placement.height as i32;

                        match img.content {
                            SwashContent::Mask => {
                                for py in 0..gh {
                                    let dy = gy + py;
                                    if dy < 0 || dy >= h as i32 {
                                        continue;
                                    }
                                    for px in 0..gw {
                                        let dx = gx + px;
                                        if dx < 0 || dx >= w as i32 {
                                            continue;
                                        }
                                        let alpha = img.data[(py * gw + px) as usize];
                                        if alpha > 0 {
                                            let blended_alpha =
                                                ((alpha as u16 * color[3] as u16) / 255) as u8;
                                            blend_pixel(
                                                pixels,
                                                w,
                                                dx as u32,
                                                dy as u32,
                                                [color[0], color[1], color[2], blended_alpha],
                                            );
                                        }
                                    }
                                }
                            }
                            SwashContent::Color => {
                                for py in 0..gh {
                                    let dy = gy + py;
                                    if dy < 0 || dy >= h as i32 {
                                        continue;
                                    }
                                    for px in 0..gw {
                                        let dx = gx + px;
                                        if dx < 0 || dx >= w as i32 {
                                            continue;
                                        }
                                        let src_idx = ((py * gw + px) * 4) as usize;
                                        if src_idx + 3 < img.data.len() {
                                            blend_pixel(
                                                pixels,
                                                w,
                                                dx as u32,
                                                dy as u32,
                                                [
                                                    img.data[src_idx],
                                                    img.data[src_idx + 1],
                                                    img.data[src_idx + 2],
                                                    img.data[src_idx + 3],
                                                ],
                                            );
                                        }
                                    }
                                }
                            }
                            SwashContent::SubpixelMask => {}
                        }
                    }
                }
            }
        }

        // 3. Desenha cursor usando a geometria do rich_layout
        if self.cursor_visible {
            let cbox = self
                .editor
                .raw_selection()
                .focus()
                .geometry(&self.rich_layout, 2.0);
            let cx = (cbox.x0 as f32 + padding).round() as i32;
            let cy = (cbox.y0 as f32 + padding - scroll_y).round() as i32;
            let ch = (cbox.y1 - cbox.y0).max(14.0).round() as i32;
            fill_rect_blend(pixels, w, h, cx, cy, 2, ch, theme.accent);
        }

        (w, h)
    }
}

fn parse_heading_prefix(line: &str, base_size: f32) -> Option<(usize, f32)> {
    let bytes = line.as_bytes();
    let mut hashes = 0usize;
    while hashes < bytes.len() && hashes < 6 && bytes[hashes] == b'#' {
        hashes += 1;
    }
    if hashes > 0 && hashes < bytes.len() && bytes[hashes] == b' ' {
        let size = match hashes {
            1 => base_size * 1.75,
            2 => base_size * 1.45,
            3 => base_size * 1.25,
            _ => base_size * 1.12,
        };
        Some((hashes + 1, size))
    } else {
        None
    }
}

fn apply_inline_styles(
    rb: &mut parley::RangedBuilder<'_, [u8; 4]>,
    line: &str,
    line_start: usize,
    cursor_on_line: bool,
    theme: DocumentThemeColors,
    muted_marker: [u8; 4],
    base_size: f32,
) {
    // **negrito**
    let mut pos = 0usize;
    while let Some(open_rel) = line[pos..].find("**") {
        let open = pos + open_rel;
        if let Some(close_rel) = line[open + 2..].find("**") {
            let close = open + 2 + close_rel;
            let inner_start = line_start + open + 2;
            let inner_end = line_start + close;
            rb.push(StyleProperty::FontWeight(FontWeight::BOLD), inner_start..inner_end);
            if !cursor_on_line {
                rb.push(StyleProperty::Brush(muted_marker), (line_start + open)..inner_start);
                rb.push(StyleProperty::Brush(muted_marker), inner_end..(inner_end + 2));
            }
            pos = close + 2;
        } else {
            break;
        }
    }

    // *itálico* (evita confundir com **)
    let mut pos = 0usize;
    while let Some(open_rel) = line[pos..].find('*') {
        let open = pos + open_rel;
        if line[open..].starts_with("**") {
            pos = open + 2;
            continue;
        }
        if let Some(close_rel) = line[open + 1..].find('*') {
            let close = open + 1 + close_rel;
            if close > open + 1 && !line[close..].starts_with("**") {
                let inner_start = line_start + open + 1;
                let inner_end = line_start + close;
                rb.push(StyleProperty::FontStyle(FontStyle::Italic), inner_start..inner_end);
                if !cursor_on_line {
                    rb.push(StyleProperty::Brush(muted_marker), (line_start + open)..inner_start);
                    rb.push(StyleProperty::Brush(muted_marker), inner_end..(inner_end + 1));
                }
                pos = close + 1;
            } else {
                pos = open + 1;
            }
        } else {
            break;
        }
    }

    // `código inline`
    let mut pos = 0usize;
    while let Some(open_rel) = line[pos..].find('`') {
        let open = pos + open_rel;
        if let Some(close_rel) = line[open + 1..].find('`') {
            let close = open + 1 + close_rel;
            let span_start = line_start + open;
            let span_end = line_start + close + 1;
            rb.push(
                StyleProperty::FontFamily(GenericFamily::Monospace.into()),
                span_start..span_end,
            );
            rb.push(StyleProperty::FontSize(base_size * 0.92), span_start..span_end);
            rb.push(StyleProperty::Brush(theme.accent), span_start..span_end);
            pos = close + 1;
        } else {
            break;
        }
    }

    // [[wikilink]]
    let mut pos = 0usize;
    while let Some(open_rel) = line[pos..].find("[[") {
        let open = pos + open_rel;
        if let Some(close_rel) = line[open + 2..].find("]]") {
            let close = open + 2 + close_rel;
            let inner_start = line_start + open + 2;
            let inner_end = line_start + close;
            rb.push(StyleProperty::Brush(theme.accent), inner_start..inner_end);
            rb.push(StyleProperty::Underline(true), inner_start..inner_end);
            if !cursor_on_line {
                rb.push(StyleProperty::Brush(muted_marker), (line_start + open)..inner_start);
                rb.push(StyleProperty::Brush(muted_marker), inner_end..(inner_end + 2));
            }
            pos = close + 2;
        } else {
            break;
        }
    }
}

fn fill_rect_blend(
    pixels: &mut [u8],
    buf_w: u32,
    buf_h: u32,
    x: i32,
    y: i32,
    rw: i32,
    rh: i32,
    rgba: [u8; 4],
) {
    if rw <= 0 || rh <= 0 || rgba[3] == 0 {
        return;
    }
    let x0 = x.max(0) as u32;
    let y0 = y.max(0) as u32;
    let x1 = (x + rw).min(buf_w as i32).max(0) as u32;
    let y1 = (y + rh).min(buf_h as i32).max(0) as u32;
    for py in y0..y1 {
        for px in x0..x1 {
            blend_pixel(pixels, buf_w, px, py, rgba);
        }
    }
}

fn blend_pixel(pixels: &mut [u8], buf_w: u32, x: u32, y: u32, src: [u8; 4]) {
    let idx = ((y * buf_w + x) * 4) as usize;
    if idx + 3 >= pixels.len() {
        return;
    }
    let a = src[3] as u32;
    if a == 255 {
        pixels[idx] = src[0];
        pixels[idx + 1] = src[1];
        pixels[idx + 2] = src[2];
        pixels[idx + 3] = 255;
        return;
    }
    if a == 0 {
        return;
    }
    let inv = 255 - a;
    pixels[idx] = ((src[0] as u32 * a + pixels[idx] as u32 * inv) / 255) as u8;
    pixels[idx + 1] = ((src[1] as u32 * a + pixels[idx + 1] as u32 * inv) / 255) as u8;
    pixels[idx + 2] = ((src[2] as u32 * a + pixels[idx + 2] as u32 * inv) / 255) as u8;
    pixels[idx + 3] = 255;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_document_editor_typing_undo_and_software_render() {
        let mut doc = DocumentEditor::new(15.0);
        doc.set_viewport(640.0, 400.0);
        doc.set_text("# Título\n## Subtítulo\nTexto com **negrito**, *itálico*, `código` e [[Link]]");
        assert!(doc.text().contains("# Título"));

        doc.insert_text("!");
        assert!(doc.text().contains("!"));

        let undo = doc.handle_key_event("z", true, false, false);
        assert_eq!(undo, DocumentKeyOutcome::Modified);

        let mut rgba = Vec::new();
        let (rw, rh) = doc.render_to_rgba8(
            DocumentThemeColors {
                background: [24, 24, 37, 255],
                text_primary: [205, 214, 244, 255],
                text_muted: [166, 173, 200, 255],
                accent: [137, 180, 250, 255],
                selection: [137, 180, 250, 80],
                surface: [49, 50, 68, 255],
            },
            &mut rgba,
        );
        assert_eq!(rw, 640);
        assert_eq!(rh, 400);
        assert_eq!(rgba.len(), 640 * 400 * 4);
    }
}
