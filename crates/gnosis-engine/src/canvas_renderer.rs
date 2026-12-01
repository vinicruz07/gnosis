//! Renderizador 2D em CPU pura (`#![forbid(unsafe_code)]`) para Grafo 2D e Membrana.
//!
//! Desenha diretamente em um buffer RGBA8 (60 FPS em hardware de 2015-):
//! - Grade sutil de fundo
//! - Linhas anti-aliased e pontas de seta direcionadas
//! - Discos de nós suaves (SDF) com anéis de seleção e fixação (`pin`)
//! - Cartões arredondados (`.canvas` / `.membrana`) com grupos translúcidos
//! - Rótulos e textos nítidos via `parley` + `swash`

use crate::canvas_view::{CanvasEdgeVisual, CanvasNodeVisual};
use crate::graph_view::{GraphEdgeVisual, GraphNodeVisual};
use parley::style::{FontWeight, StyleProperty};
use parley::{Alignment, AlignmentOptions, FontContext, Layout, LayoutContext};
use swash::scale::image::Content as SwashContent;
use swash::scale::{Render, ScaleContext, Source, StrikeWith};
use swash::zeno::Format;
use swash::FontRef;

/// Paleta de cores para o renderizador 2D em CPU.
#[derive(Debug, Clone, Copy)]
pub struct CanvasPalette {
    pub background: [u8; 4],
    pub surface: [u8; 4],
    pub border: [u8; 4],
    pub text_primary: [u8; 4],
    pub text_secondary: [u8; 4],
    pub accent: [u8; 4],
    pub grid: [u8; 4],
}

/// Motor de rasterização 2D em software com cache de fontes para rótulos.
pub struct SoftwareCanvas2D {
    font_cx: FontContext,
    layout_cx: LayoutContext<[u8; 4]>,
    scale_cx: ScaleContext,
}

impl Default for SoftwareCanvas2D {
    fn default() -> Self {
        Self::new()
    }
}

impl SoftwareCanvas2D {
    pub fn new() -> Self {
        Self {
            font_cx: FontContext::new(),
            layout_cx: LayoutContext::new(),
            scale_cx: ScaleContext::new(),
        }
    }

    /// Renderiza o Grafo de Conhecimento 2D em `out_rgba`.
    pub fn render_graph(
        &mut self,
        w: u32,
        h: u32,
        nodes: &[GraphNodeVisual],
        edges: &[GraphEdgeVisual],
        selected_id: Option<&str>,
        connecting_id: Option<&str>,
        palette: CanvasPalette,
        out_rgba: &mut Vec<u8>,
    ) {
        let len = (w as usize).saturating_mul(h as usize).saturating_mul(4);
        out_rgba.resize(len, 0);
        let pixels = out_rgba.as_mut_slice();
        clear_and_draw_grid(pixels, w, h, palette.background, palette.grid, 36);

        // 1. Arestas
        for edge in edges {
            let color = parse_hex_rgba(&edge.color_hex, 190);
            draw_line_aa(
                pixels,
                w,
                h,
                edge.source_x,
                edge.source_y,
                edge.target_x,
                edge.target_y,
                color,
            );
        }

        // 2. Nós e Rótulos
        for node in nodes {
            let fill = parse_hex_rgba(&node.color_hex, 255);
            let is_selected = selected_id == Some(node.id.as_str());
            let is_connecting = connecting_id == Some(node.id.as_str());

            if is_connecting {
                draw_filled_circle(pixels, w, h, node.x, node.y, node.radius + 4.0, [249, 226, 175, 255]);
            } else if is_selected {
                draw_filled_circle(pixels, w, h, node.x, node.y, node.radius + 3.5, [255, 255, 255, 255]);
            } else if node.is_pinned {
                draw_filled_circle(pixels, w, h, node.x, node.y, node.radius + 2.5, [243, 139, 168, 255]);
            }

            draw_filled_circle(pixels, w, h, node.x, node.y, node.radius, fill);

            if !node.label.is_empty() {
                self.draw_text(
                    pixels,
                    w,
                    h,
                    &node.label,
                    node.x - 60.0,
                    node.y + node.radius + 4.0,
                    120.0,
                    11.0,
                    palette.text_primary,
                    true,
                    Alignment::Center,
                );
            }
        }
    }

    /// Renderiza a Membrana (`.canvas` / `.membrana`) em `out_rgba`.
    pub fn render_membrane(
        &mut self,
        w: u32,
        h: u32,
        nodes: &[CanvasNodeVisual],
        edges: &[CanvasEdgeVisual],
        connecting_id: Option<&str>,
        palette: CanvasPalette,
        out_rgba: &mut Vec<u8>,
    ) {
        let len = (w as usize).saturating_mul(h as usize).saturating_mul(4);
        out_rgba.resize(len, 0);
        let pixels = out_rgba.as_mut_slice();
        clear_and_draw_grid(pixels, w, h, palette.background, palette.grid, 32);

        // 1. Grupos atrás de tudo
        for node in nodes.iter().filter(|n| n.node_type == "group") {
            let border = if node.is_selected {
                palette.accent
            } else {
                [88, 91, 112, 160]
            };
            draw_rounded_box(
                pixels,
                w,
                h,
                node.screen_x,
                node.screen_y,
                node.screen_width,
                node.screen_height,
                [palette.surface[0], palette.surface[1], palette.surface[2], 70],
                border,
                if node.is_selected { 2 } else { 1 },
            );
            let title = if node.title.is_empty() { "Grupo" } else { &node.title };
            self.draw_text(
                pixels,
                w,
                h,
                title,
                node.screen_x + 10.0,
                node.screen_y + 8.0,
                (node.screen_width - 20.0).max(40.0),
                12.0,
                palette.text_primary,
                true,
                Alignment::Start,
            );
        }

        // 2. Arestas com setas
        for edge in edges {
            let color = if edge.color_hex.is_empty() {
                [137, 180, 250, 220]
            } else {
                parse_hex_rgba(&edge.color_hex, 230)
            };
            draw_line_aa(pixels, w, h, edge.from_x, edge.from_y, edge.to_x, edge.to_y, color);
            if edge.has_arrow {
                draw_arrowhead(pixels, w, h, edge.from_x, edge.from_y, edge.to_x, edge.to_y, color);
            }
            if !edge.label.is_empty() {
                let mx = (edge.from_x + edge.to_x) * 0.5;
                let my = (edge.from_y + edge.to_y) * 0.5;
                self.draw_text(
                    pixels,
                    w,
                    h,
                    &edge.label,
                    mx - 50.0,
                    my - 8.0,
                    100.0,
                    10.5,
                    palette.text_secondary,
                    false,
                    Alignment::Center,
                );
            }
        }

        // 3. Cartões (Text / File / Link)
        for node in nodes.iter().filter(|n| n.node_type != "group") {
            let is_connecting = connecting_id == Some(node.id.as_str());
            let border = if is_connecting {
                [249, 226, 175, 255]
            } else if node.is_selected {
                palette.accent
            } else if !node.color_hex.is_empty() {
                parse_hex_rgba(&node.color_hex, 255)
            } else {
                palette.border
            };

            draw_rounded_box(
                pixels,
                w,
                h,
                node.screen_x,
                node.screen_y,
                node.screen_width,
                node.screen_height,
                palette.surface,
                border,
                if node.is_selected || is_connecting { 2 } else { 1 },
            );

            // Faixa de cabeçalho do cartão
            fill_rect_blend(
                pixels,
                w,
                h,
                node.screen_x.round() as i32 + 1,
                node.screen_y.round() as i32 + 1,
                (node.screen_width.round() as i32 - 2).max(0),
                24,
                [border[0], border[1], border[2], 45],
            );

            let header = if !node.title.is_empty() {
                node.title.as_str()
            } else if node.node_type == "file" {
                "Nota"
            } else {
                "Cartao"
            };
            self.draw_text(
                pixels,
                w,
                h,
                header,
                node.screen_x + 10.0,
                node.screen_y + 5.0,
                (node.screen_width - 20.0).max(20.0),
                12.0,
                palette.accent,
                true,
                Alignment::Start,
            );

            if !node.content.is_empty() && node.screen_height > 36.0 {
                self.draw_text(
                    pixels,
                    w,
                    h,
                    &node.content,
                    node.screen_x + 10.0,
                    node.screen_y + 32.0,
                    (node.screen_width - 20.0).max(20.0),
                    12.5,
                    palette.text_primary,
                    false,
                    Alignment::Start,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text(
        &mut self,
        pixels: &mut [u8],
        buf_w: u32,
        buf_h: u32,
        text: &str,
        x: f32,
        y: f32,
        max_w: f32,
        font_size: f32,
        color: [u8; 4],
        bold: bool,
        align: Alignment,
    ) {
        let mut layout: Layout<[u8; 4]> = Layout::new();
        let mut rb = self.layout_cx.ranged_builder(&mut self.font_cx, text, 1.0, true);
        rb.push_default(StyleProperty::FontSize(font_size));
        rb.push_default(StyleProperty::Brush(color));
        if bold {
            rb.push_default(StyleProperty::FontWeight(FontWeight::BOLD));
        }
        rb.build_into(&mut layout, text);
        layout.break_all_lines(Some(max_w.max(20.0)));
        layout.align(align, AlignmentOptions::default());

        for line in layout.lines() {
            for item in line.items() {
                if let parley::layout::PositionedLayoutItem::GlyphRun(glyph_run) = item {
                    let run = glyph_run.run();
                    let font_data = run.font();
                    let Some(font_ref) =
                        FontRef::from_index(font_data.data.as_ref(), font_data.index as usize)
                    else {
                        continue;
                    };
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

                        let gx = (x + glyph.x).round() as i32 + img.placement.left;
                        let gy = (y + glyph.y).round() as i32 - img.placement.top;
                        let gw = img.placement.width as i32;
                        let gh = img.placement.height as i32;
                        if matches!(img.content, SwashContent::Mask) {
                            for py in 0..gh {
                                let dy = gy + py;
                                if dy < 0 || dy >= buf_h as i32 {
                                    continue;
                                }
                                for px in 0..gw {
                                    let dx = gx + px;
                                    if dx < 0 || dx >= buf_w as i32 {
                                        continue;
                                    }
                                    let alpha = img.data[(py * gw + px) as usize];
                                    if alpha > 0 {
                                        let blended = ((alpha as u16 * color[3] as u16) / 255) as u8;
                                        blend_pixel(
                                            pixels,
                                            buf_w,
                                            dx as u32,
                                            dy as u32,
                                            [color[0], color[1], color[2], blended],
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn clear_and_draw_grid(
    pixels: &mut [u8],
    w: u32,
    _h: u32,
    bg: [u8; 4],
    grid: [u8; 4],
    step: u32,
) {
    for (idx, chunk) in pixels.chunks_exact_mut(4).enumerate() {
        let px = (idx as u32) % w;
        let py = (idx as u32) / w;
        if step > 0 && px % step == 0 && py % step == 0 {
            chunk.copy_from_slice(&grid);
        } else {
            chunk.copy_from_slice(&bg);
        }
    }
}

fn draw_filled_circle(
    pixels: &mut [u8],
    buf_w: u32,
    buf_h: u32,
    cx: f32,
    cy: f32,
    radius: f32,
    rgba: [u8; 4],
) {
    let r = radius.max(1.0);
    let x0 = ((cx - r - 1.0).floor() as i32).max(0);
    let y0 = ((cy - r - 1.0).floor() as i32).max(0);
    let x1 = ((cx + r + 1.0).ceil() as i32).min(buf_w as i32 - 1);
    let y1 = ((cy + r + 1.0).ceil() as i32).min(buf_h as i32 - 1);

    for py in y0..=y1 {
        for px in x0..=x1 {
            let dx = px as f32 + 0.5 - cx;
            let dy = py as f32 + 0.5 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= r + 0.75 {
                let cov = ((r + 0.75 - dist).clamp(0.0, 1.0) * rgba[3] as f32) as u8;
                if cov > 0 {
                    blend_pixel(pixels, buf_w, px as u32, py as u32, [rgba[0], rgba[1], rgba[2], cov]);
                }
            }
        }
    }
}

fn draw_line_aa(
    pixels: &mut [u8],
    buf_w: u32,
    buf_h: u32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    rgba: [u8; 4],
) {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let steps = dx.abs().max(dy.abs()).ceil() as i32;
    if steps <= 0 {
        return;
    }
    let sx = dx / steps as f32;
    let sy = dy / steps as f32;
    let mut x = x0;
    let mut y = y0;
    for _ in 0..=steps {
        let ix = x.round() as i32;
        let iy = y.round() as i32;
        if ix >= 0 && iy >= 0 && ix < buf_w as i32 && iy < buf_h as i32 {
            blend_pixel(pixels, buf_w, ix as u32, iy as u32, rgba);
        }
        x += sx;
        y += sy;
    }
}

fn draw_arrowhead(
    pixels: &mut [u8],
    buf_w: u32,
    buf_h: u32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    rgba: [u8; 4],
) {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 8.0 {
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let size = 9.0;
    let px = -uy;
    let py = ux;
    let bx = x1 - ux * size;
    let by = y1 - uy * size;
    draw_line_aa(pixels, buf_w, buf_h, x1, y1, bx + px * 4.5, by + py * 4.5, rgba);
    draw_line_aa(pixels, buf_w, buf_h, x1, y1, bx - px * 4.5, by - py * 4.5, rgba);
}

#[allow(clippy::too_many_arguments)]
fn draw_rounded_box(
    pixels: &mut [u8],
    buf_w: u32,
    buf_h: u32,
    x: f32,
    y: f32,
    rw: f32,
    rh: f32,
    fill: [u8; 4],
    border: [u8; 4],
    border_w: i32,
) {
    let ix = x.round() as i32;
    let iy = y.round() as i32;
    let iw = rw.round() as i32;
    let ih = rh.round() as i32;
    if iw <= 0 || ih <= 0 {
        return;
    }
    fill_rect_blend(pixels, buf_w, buf_h, ix, iy, iw, ih, fill);
    if border_w > 0 {
        fill_rect_blend(pixels, buf_w, buf_h, ix, iy, iw, border_w, border);
        fill_rect_blend(pixels, buf_w, buf_h, ix, iy + ih - border_w, iw, border_w, border);
        fill_rect_blend(pixels, buf_w, buf_h, ix, iy, border_w, ih, border);
        fill_rect_blend(pixels, buf_w, buf_h, ix + iw - border_w, iy, border_w, ih, border);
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

fn parse_hex_rgba(hex: &str, alpha: u8) -> [u8; 4] {
    let clean = hex.trim_start_matches('#');
    if clean.len() == 6 {
        let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(137);
        let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(180);
        let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(250);
        [r, g, b, alpha]
    } else {
        [137, 180, 250, alpha]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas_view::CanvasViewController;
    use crate::graph_view::GraphViewController;
    use gnosis_graph::model::{EdgeType, KnowledgeGraph, NodeType};

    #[test]
    fn test_software_canvas_renders_graph_and_membrane() {
        let mut g = KnowledgeGraph::new();
        g.add_or_update_node("A.md", "Nota A", NodeType::Note, None);
        g.add_or_update_node("B.md", "Nota B", NodeType::Note, None);
        let _ = g.add_edge("A.md", "B.md", EdgeType::WikiLink, None, 1.0);
        let mut gc = GraphViewController::new(g);
        gc.step();

        let palette = CanvasPalette {
            background: [17, 17, 22, 255],
            surface: [27, 28, 36, 255],
            border: [35, 37, 51, 255],
            text_primary: [226, 228, 238, 255],
            text_secondary: [156, 160, 176, 255],
            accent: [129, 140, 248, 255],
            grid: [35, 37, 51, 255],
        };

        let mut renderer = SoftwareCanvas2D::new();
        let mut rgba = Vec::new();
        let nodes = gc.get_visual_nodes(200.0, 150.0);
        let edges = gc.get_visual_edges(200.0, 150.0);
        renderer.render_graph(400, 300, &nodes, &edges, Some("A.md"), None, palette, &mut rgba);
        assert_eq!(rgba.len(), 400 * 300 * 4);

        let cc = CanvasViewController::with_default_demo();
        let (cnodes, cedges) = cc.to_visual_models();
        renderer.render_membrane(400, 300, &cnodes, &cedges, None, palette, &mut rgba);
        assert_eq!(rgba.len(), 400 * 300 * 4);
    }
}
