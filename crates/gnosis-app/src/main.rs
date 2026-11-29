//! Ponto de entrada do aplicativo Gnosis Desktop.
//!
//! Inicialização do Slint UI com renderizador leve, abas, split view,
//! Quick Switcher, editor ágil, Grafo 2D e sistema dinâmico de temas místico via TOML.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![deny(unsafe_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]

use gnosis_app::document_editor::{DocumentEditor, DocumentKeyOutcome, DocumentThemeColors};
use gnosis_app::runtime::{self, RenderBackendMode};

use gnosis_app::{
    AppState, AppWindow, CanvasEdgeSlint, CanvasEdgeVisual, CanvasNodeSlint, CanvasNodeVisual,
    CanvasViewController, ConnectedPeerInfo, ContextMenuItem, EditorController, EditorMode,
    EditorPane, GraphEdgeSlint, GraphEdgeVisual, GraphNodeSlint, GraphNodeVisual,
    GraphViewController, GrimoireItemData, GrimoireManager, PeerData, QuickItem, QuickItemData,
    QuickMode, QuickSwitcherManager, RenderBlockData, RenderBlockModel, SettingsController,
    SplitDirection, StickerItem, StickerItemSlint, StickerPickerController, SyncDialogController,
    TabData, TabManager, Theme, ThemeColors, ThemeManager, TreeItemData, TreeItemModel,
};

use gnosis_graph::model::{KnowledgeGraph, NodeType};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::sync::{Arc, Mutex};
use tracing::info;

fn parse_color(hex: &str) -> slint::Color {
    let clean = hex.trim_start_matches('#');
    if clean.len() == 6 {
        let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(0);
        let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(0);
        let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(0);
        slint::Color::from_argb_u8(255, r, g, b)
    } else {
        slint::Color::from_argb_u8(255, 30, 30, 46)
    }
}

fn apply_theme_to_slint(app: &AppWindow, theme: &ThemeColors) {
    let slint_theme = app.global::<Theme>();
    slint_theme.set_active_theme_name(theme.name.as_str().into());
    slint_theme.set_background(parse_color(&theme.background));
    slint_theme.set_sidebar_bg(parse_color(&theme.sidebar_bg));
    slint_theme.set_surface(parse_color(&theme.surface));
    slint_theme.set_surface_hover(parse_color(&theme.surface_hover));
    slint_theme.set_surface_active(parse_color(&theme.surface_active));
    slint_theme.set_text_primary(parse_color(&theme.text_primary));
    slint_theme.set_text_secondary(parse_color(&theme.text_secondary));
    slint_theme.set_text_muted(parse_color(&theme.text_muted));
    slint_theme.set_accent(parse_color(&theme.accent));
    slint_theme.set_border(parse_color(&theme.border));
    slint_theme.set_success(parse_color(&theme.success));
    slint_theme.set_warning(parse_color(&theme.warning));
    slint_theme.set_danger(parse_color(&theme.danger));
}

fn to_slint_tree(items: &[TreeItemModel]) -> Vec<TreeItemData> {
    items
        .iter()
        .map(|item| TreeItemData {
            id: item.id.as_str().into(),
            name: item.name.as_str().into(),
            path: item.path.as_str().into(),
            is_folder: item.is_folder,
            is_expanded: item.is_expanded,
            indent_level: item.indent_level,
            is_active: item.is_active,
            icon: item.icon.as_str().into(),
        })
        .collect()
}

fn to_slint_tabs(pane: &EditorPane) -> Vec<TabData> {
    pane.tabs
        .iter()
        .enumerate()
        .map(|(idx, tab)| TabData {
            id: tab.id.as_str().into(),
            title: tab.title.as_str().into(),
            path: tab.path.as_str().into(),
            is_active: idx == pane.active_tab_index,
            is_pinned: tab.is_pinned,
            is_modified: tab.is_modified,
            icon: tab.icon.as_deref().unwrap_or("").into(),
        })
        .collect()
}


fn to_slint_quick_items(items: &[QuickItem], selected_idx: usize) -> Vec<QuickItemData> {
    items
        .iter()
        .enumerate()
        .map(|(idx, item)| QuickItemData {
            id: item.id.as_str().into(),
            title: item.title.as_str().into(),
            subtitle: item.subtitle.as_str().into(),
            icon: item.item_type.icon().into(),
            is_selected: idx == selected_idx,
        })
        .collect()
}

fn to_slint_ast_blocks(blocks: &[RenderBlockModel]) -> Vec<RenderBlockData> {
    blocks
        .iter()
        .map(|b| RenderBlockData {
            id: b.id as i32,
            kind: b.kind.as_str().into(),
            text: b.text.as_str().into(),
            raw_text: b.raw_text.as_str().into(),
            extra: b.extra.as_str().into(),
            is_checked: b.is_checked,
            is_editing: b.is_editing,
            is_editing_math: b.is_editing_math,
        })
        .collect()
}

fn to_slint_peers(peers: &[ConnectedPeerInfo]) -> Vec<PeerData> {
    peers
        .iter()
        .map(|p| PeerData {
            id: p.peer_id.as_str().into(),
            name: p.name.as_str().into(),
            color_hex: p.color_hex.as_str().into(),
            active_note: p.active_note.as_str().into(),
            is_online: p.is_online,
        })
        .collect()
}

fn to_slint_stickers(items: &[StickerItem]) -> Vec<StickerItemSlint> {
    items
        .iter()
        .map(|s| StickerItemSlint {
            id: s.id.as_str().into(),
            icon: s.icon.as_str().into(),
            name: s.name.as_str().into(),
            category: s.category.as_str().into(),
        })
        .collect()
}

fn parse_hex_color(hex: &str) -> slint::Color {
    let clean = hex.trim_start_matches('#');
    if clean.len() == 6 {
        let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(137);
        let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(180);
        let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(250);
        slint::Color::from_argb_u8(255, r, g, b)
    } else {
        slint::Color::from_argb_u8(255, 137, 180, 250)
    }
}

fn to_slint_graph_nodes(nodes: &[GraphNodeVisual]) -> Vec<GraphNodeSlint> {
    nodes
        .iter()
        .map(|n| GraphNodeSlint {
            id: n.id.as_str().into(),
            label: n.label.as_str().into(),
            x: n.x,
            y: n.y,
            radius: n.radius,
            color: parse_hex_color(&n.color_hex),
            is_pinned: n.is_pinned,
        })
        .collect()
}

fn to_slint_graph_edges(edges: &[GraphEdgeVisual]) -> Vec<GraphEdgeSlint> {
    edges
        .iter()
        .map(|e| GraphEdgeSlint {
            source_x: e.source_x,
            source_y: e.source_y,
            target_x: e.target_x,
            target_y: e.target_y,
            color: parse_hex_color(&e.color_hex),
        })
        .collect()
}

fn to_slint_canvas_nodes(nodes: &[CanvasNodeVisual]) -> Vec<CanvasNodeSlint> {
    nodes
        .iter()
        .map(|n| CanvasNodeSlint {
            id: n.id.as_str().into(),
            node_type: n.node_type.as_str().into(),
            screen_x: n.screen_x,
            screen_y: n.screen_y,
            screen_width: n.screen_width,
            screen_height: n.screen_height,
            color_hex: n.color_hex.as_str().into(),
            title: n.title.as_str().into(),
            content: n.content.as_str().into(),
            subpath: n.subpath.as_str().into(),
            is_selected: n.is_selected,
            is_editing: n.is_editing,
        })
        .collect()
}

fn to_slint_canvas_edges(edges: &[CanvasEdgeVisual]) -> Vec<CanvasEdgeSlint> {
    edges
        .iter()
        .map(|e| CanvasEdgeSlint {
            id: e.id.as_str().into(),
            from_node: e.from_node.as_str().into(),
            from_x: e.from_x,
            from_y: e.from_y,
            to_node: e.to_node.as_str().into(),
            to_x: e.to_x,
            to_y: e.to_y,
            color_hex: e.color_hex.as_str().into(),
            label: e.label.as_str().into(),
            has_arrow: e.has_arrow,
        })
        .collect()
}

fn to_slint_grimoires(
    known: &[gnosis_app::grimoire::GrimoireInfo],
    active_id: Option<&str>,
) -> Vec<GrimoireItemData> {
    known
        .iter()
        .map(|g| GrimoireItemData {
            id: g.id.as_str().into(),
            name: g.name.as_str().into(),
            path: g.path.to_string_lossy().as_ref().into(),
            is_active: active_id == Some(g.id.as_str()),
            is_favorite: g.is_favorite,
        })
        .collect()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    runtime::init_logging();
    let (active_renderer_mode, active_engine_desc) = runtime::configure_renderer_env();
    info!(
        "Inicializando Gnosis - Temas Místicos via TOML (Abyss, Aether, Arcana, Boreas) | Motor: {}",
        active_engine_desc
    );

    // Instancia janela principal Slint com fallback automático para Software caso falhe
    let app = runtime::run_or_fallback_to_software(AppWindow::new)?;

    // Inicializa gerenciador de temas com estética mística
    let theme_mgr = ThemeManager::new();
    let initial_theme = theme_mgr.active_theme().clone();
    apply_theme_to_slint(&app, &initial_theme);

    // Inicializa gerenciador de Grimórios (Vaults) garantindo uma pasta real no disco
    let mut grimoire_mgr = GrimoireManager::default();
    if grimoire_mgr.active_grimoire().is_none() {
        if let Err(err) = grimoire_mgr.ensure_default_grimoire() {
            tracing::warn!("Falha ao inicializar Grimório padrão no disco: {}", err);
        }
    }
    let initial_grimoire_name = if let Some(active) = grimoire_mgr.active_grimoire() {
        active.name.clone()
    } else {
        "Meu Grimório".to_string()
    };
    let initial_grimoire_path = if let Some(active) = grimoire_mgr.active_grimoire() {
        active.path.to_string_lossy().to_string()
    } else {
        "vault".to_string()
    };

    // Inicializa estado do Grimório e árvore real de arquivos e pastas
    let mut state = AppState::new(initial_grimoire_name.clone(), initial_grimoire_path.clone());
    app.set_vault_name(initial_grimoire_name.as_str().into());

    let (scanned_files, scanned_folders) = grimoire_mgr.scan_active_grimoire_entries();
    state.populate_from_scan(&scanned_files, &scanned_folders);

    // Abre a primeira nota .md real do Grimório (ou estado vazio se o cofre estiver vazio)
    let first_md_opt = scanned_files
        .iter()
        .find(|p| p.ends_with(".md") || p.ends_with(".markdown"))
        .cloned();

    let mut tab_mgr = TabManager::new();
    let (initial_note_path, initial_note_title, initial_note_content) =
        if let Some(ref rel_path) = first_md_opt {
            let content = grimoire_mgr.read_entry_text(rel_path).unwrap_or_default();
            let title = gnosis_app::tabs::clean_title_from_path(rel_path).to_string();
            state.select_note(rel_path, &content);
            let icon = if state.active_note_icon.is_empty() {
                None
            } else {
                Some(state.active_note_icon.clone())
            };
            tab_mgr.open_note_with_icon(rel_path, &title, icon);
            (rel_path.clone(), title, content)
        } else {
            (String::new(), "Nenhuma nota aberta".to_string(), String::new())
        };

    // Inicializa controlador do editor com Ropey usando o conteúdo real do disco
    let editor_ctrl = EditorController::new(&initial_note_path, &initial_note_content);

    // Inicializa Quick Switcher com os arquivos reais catalogados
    let mut quick_mgr = QuickSwitcherManager::new();
    for entry in &state.entries {
        if !entry.is_folder {
            quick_mgr.register_note(&entry.path, &entry.name);
        }
    }

    // Inicializa Grafo de Conhecimento a partir dos arquivos reais do Grimório
    let mut knowledge_graph = KnowledgeGraph::new();
    for entry in &state.entries {
        if !entry.is_folder {
            knowledge_graph.add_or_update_node(&entry.path, &entry.name, NodeType::Note, None);
        }
    }

    let mut graph_ctrl = GraphViewController::new(knowledge_graph);
    if let Some(active) = grimoire_mgr.active_grimoire() {
        let default_grafo = active.path.join("universo.grafo");
        if default_grafo.exists() {
            let _ = graph_ctrl.load_from_grafo_file(&default_grafo);
        }
    }
    for _ in 0..30 {
        graph_ctrl.step();
    }

    // Configura propriedades iniciais na janela
    app.set_vault_name(state.vault_name.as_str().into());
    app.set_active_note_title(initial_note_title.as_str().into());
    app.set_active_note_icon(state.active_note_icon.as_str().into());
    app.set_active_note_content(editor_ctrl.content().as_str().into());
    app.set_is_editing(editor_ctrl.mode == EditorMode::Edit);
    app.set_word_count(editor_ctrl.word_count() as i32);
    app.set_char_count(editor_ctrl.char_count() as i32);
    app.set_sidebar_collapsed(state.sidebar_collapsed);
    app.set_sync_status("Sincronizado (Local)".into());
    app.set_can_go_back(tab_mgr.history.can_go_back());
    app.set_can_go_forward(tab_mgr.history.can_go_forward());
    app.set_is_split(false);
    app.set_quick_switcher_open(false);
    app.set_is_graph_view(false);

    let sync_ctrl = SyncDialogController::new();
    app.set_sync_modal_open(false);
    app.set_sync_modal_connected(false);
    app.set_sync_modal_room_code("".into());
    app.set_sync_modal_status("Pronto para conectar.".into());
    app.set_sync_modal_peers(ModelRc::new(VecModel::from(to_slint_peers(&sync_ctrl.peers))));

    let sticker_ctrl = StickerPickerController::new();
    let initial_stickers = to_slint_stickers(sticker_ctrl.all_items());
    app.set_sticker_picker_open(false);
    app.set_sticker_picker_category("Todos".into());
    app.set_sticker_picker_items(ModelRc::new(VecModel::from(initial_stickers)));

    let initial_tree = to_slint_tree(&state.visible_tree_items());
    app.set_file_tree(ModelRc::new(VecModel::from(initial_tree)));

    let initial_tabs = to_slint_tabs(tab_mgr.active_pane());
    app.set_tabs(ModelRc::new(VecModel::from(initial_tabs)));

    let initial_ast = to_slint_ast_blocks(&editor_ctrl.generate_render_blocks());
    app.set_ast_blocks(ModelRc::new(VecModel::from(initial_ast)));

    let initial_nodes = to_slint_graph_nodes(&graph_ctrl.get_visual_nodes(400.0, 300.0));
    let initial_edges = to_slint_graph_edges(&graph_ctrl.get_visual_edges(400.0, 300.0));
    app.set_graph_nodes(ModelRc::new(VecModel::from(initial_nodes)));
    app.set_graph_edges(ModelRc::new(VecModel::from(initial_edges)));
    app.set_graph_is_sleeping(graph_ctrl.is_sleeping());

    let canvas_ctrl = CanvasViewController::with_default_demo();
    let (initial_c_nodes, initial_c_edges) = canvas_ctrl.to_visual_models();
    app.set_is_canvas_view(false);
    app.set_canvas_zoom_level(canvas_ctrl.zoom);
    app.set_canvas_node_count(canvas_ctrl.canvas_data.node_count() as i32);
    app.set_canvas_edge_count(canvas_ctrl.canvas_data.edge_count() as i32);
    app.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&initial_c_nodes))));
    app.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&initial_c_edges))));

    let mut settings_ctrl = SettingsController::new();
    settings_ctrl.settings_mut().engine_info = active_engine_desc.to_string();
    settings_ctrl.settings_mut().renderer_mode = active_renderer_mode.as_str().to_string();
    settings_ctrl.settings_mut().confirm_before_delete = runtime::load_confirm_before_delete();
    let s = settings_ctrl.settings();
    app.set_settings_open(settings_ctrl.is_open());
    app.set_settings_active_tab(settings_ctrl.active_tab_index());
    app.set_settings_font_size(s.font_size as i32);
    app.set_settings_line_wrapping(s.line_wrapping);
    app.set_settings_tab_size(s.tab_size as i32);
    app.set_settings_default_live_preview(s.default_live_preview);
    app.set_settings_compact_mode(s.compact_mode);
    app.set_settings_theme_name("Abyss".into());
    app.set_settings_engine_info(s.engine_info.as_str().into());
    app.set_settings_renderer_mode(active_renderer_mode.display_label().into());
    app.set_settings_confirm_before_delete(s.confirm_before_delete);
    app.set_settings_app_version(s.version.as_str().into());

    let initial_grimoires = to_slint_grimoires(
        grimoire_mgr.known_grimoires(),
        grimoire_mgr.active_grimoire().map(|g| g.id.as_str()),
    );
    app.set_grimoires_list(ModelRc::new(VecModel::from(initial_grimoires)));
    app.set_grimoire_modal_open(false);
    app.set_grimoire_active_section(0);
    app.set_grimoire_new_name("Meu Novo Grimório".into());
    app.set_grimoire_new_parent_path(".".into());
    app.set_grimoire_open_path("".into());
    app.set_grimoire_status_message("".into());
    app.set_grimoire_status_is_error(false);

    // Detecção e inicialização do modo Mobile (Fase 18)
    let is_mobile_detected = cfg!(target_os = "android") || std::env::var("GNOSIS_MOBILE").is_ok();
    if is_mobile_detected {
        state.set_mobile(true);
        app.set_is_mobile(true);
    }
    app.set_mobile_drawer_open(false);

    let state_arc = Arc::new(Mutex::new(state));
    let tab_arc = Arc::new(Mutex::new(tab_mgr));
    let editor_arc = Arc::new(Mutex::new(editor_ctrl));
    let quick_arc = Arc::new(Mutex::new(quick_mgr));
    let graph_arc = Arc::new(Mutex::new(graph_ctrl));
    let canvas_arc = Arc::new(Mutex::new(canvas_ctrl));
    let theme_arc = Arc::new(Mutex::new(theme_mgr));
    let sync_arc = Arc::new(Mutex::new(sync_ctrl));
    let sticker_arc = Arc::new(Mutex::new(sticker_ctrl));
    let settings_arc = Arc::new(Mutex::new(settings_ctrl));
    let grimoire_arc = Arc::new(Mutex::new(grimoire_mgr));
    let mut doc_editor_ctrl = DocumentEditor::new(15.0);
    doc_editor_ctrl.set_text(&initial_note_content);
    let doc_editor_arc = Arc::new(Mutex::new(doc_editor_ctrl));
    let dirty_since: Arc<Mutex<Option<std::time::Instant>>> = Arc::new(Mutex::new(None));
    let active_grafo_rel: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let app_weak = app.as_weak();

    fn parse_rgba_bytes(hex: &str, alpha: u8) -> [u8; 4] {
        let clean = hex.trim_start_matches('#');
        if clean.len() == 6 {
            let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(30);
            let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(30);
            let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(46);
            [r, g, b, alpha]
        } else {
            [30, 30, 46, alpha]
        }
    }

    fn theme_to_doc_colors(theme: &ThemeColors) -> DocumentThemeColors {
        let accent = parse_rgba_bytes(&theme.accent, 255);
        DocumentThemeColors {
            background: parse_rgba_bytes(&theme.background, 255),
            text_primary: parse_rgba_bytes(&theme.text_primary, 255),
            text_muted: parse_rgba_bytes(&theme.text_muted, 255),
            accent,
            selection: [accent[0], accent[1], accent[2], 75],
            surface: parse_rgba_bytes(&theme.surface, 255),
        }
    }

    fn render_doc_surface(
        app_weak: &slint::Weak<AppWindow>,
        doc_editor_arc: &Arc<Mutex<DocumentEditor>>,
        theme_arc: &Arc<Mutex<ThemeManager>>,
    ) {
        let colors = theme_arc
            .lock()
            .map(|tm| theme_to_doc_colors(tm.active_theme()))
            .unwrap_or(DocumentThemeColors {
                background: [24, 24, 37, 255],
                text_primary: [205, 214, 244, 255],
                text_muted: [166, 173, 200, 255],
                accent: [137, 180, 250, 255],
                selection: [137, 180, 250, 75],
                surface: [49, 50, 68, 255],
            });
        if let Ok(mut doc) = doc_editor_arc.lock() {
            let img = doc.render_to_slint_image(colors);
            if let Some(w) = app_weak.upgrade() {
                w.set_doc_surface_image(img);
            }
        }
    }

    fn save_active_note_to_disk(
        app_weak: &slint::Weak<AppWindow>,
        grimoire_arc: &Arc<Mutex<GrimoireManager>>,
        editor_arc: &Arc<Mutex<EditorController>>,
        tab_arc: &Arc<Mutex<TabManager>>,
        dirty_since: &Arc<Mutex<Option<std::time::Instant>>>,
    ) {
        let snapshot = editor_arc.lock().ok().and_then(|ed| {
            let p = ed.note_path.trim().to_string();
            let is_md = p.ends_with(".md") || p.ends_with(".markdown");
            if is_md {
                Some((p, ed.content()))
            } else {
                None
            }
        });

        let Some((rel_path, content)) = snapshot else {
            return;
        };

        let saved = grimoire_arc
            .lock()
            .ok()
            .and_then(|gm| gm.write_entry_text(&rel_path, &content).ok())
            .is_some();

        if saved {
            if let Ok(mut ds) = dirty_since.lock() {
                *ds = None;
            }
            if let Ok(mut tm) = tab_arc.lock() {
                if let Some(tab) = tm.active_pane_mut().active_tab_mut() {
                    if tab.path == rel_path {
                        tab.is_modified = false;
                    }
                }
                if let Some(w) = app_weak.upgrade() {
                    let tabs = to_slint_tabs(tm.active_pane());
                    w.set_tabs(ModelRc::new(VecModel::from(tabs)));
                    w.set_sync_status("Salvo no disco".into());
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn open_vault_document(
        rel_path: &str,
        app_weak: &slint::Weak<AppWindow>,
        state_arc: &Arc<Mutex<AppState>>,
        tab_arc: &Arc<Mutex<TabManager>>,
        editor_arc: &Arc<Mutex<EditorController>>,
        canvas_arc: &Arc<Mutex<CanvasViewController>>,
        graph_arc: &Arc<Mutex<GraphViewController>>,
        grimoire_arc: &Arc<Mutex<GrimoireManager>>,
        dirty_since: &Arc<Mutex<Option<std::time::Instant>>>,
        active_grafo_rel: &Arc<Mutex<Option<String>>>,
    ) {
        // Salva a nota anterior caso haja alterações pendentes antes de trocar
        let is_dirty = dirty_since.lock().ok().and_then(|d| *d).is_some();
        if is_dirty {
            save_active_note_to_disk(app_weak, grimoire_arc, editor_arc, tab_arc, dirty_since);
        }

        let note_str = rel_path.trim();
        if note_str.is_empty() {
            return;
        }

        let kind = gnosis_core::path::DocumentKind::from_path_str(note_str);
        let is_membrane = kind.is_membrane();
        let is_grafo = note_str.ends_with(".grafo");
        let title = gnosis_app::tabs::clean_title_from_path(note_str)
            .trim_end_matches(".grafo")
            .to_string();

        let disk_content = grimoire_arc
            .lock()
            .ok()
            .and_then(|gm| gm.read_entry_text(note_str).ok())
            .unwrap_or_default();

        let mut icon_opt: Option<String> = None;
        if let Ok(mut st) = state_arc.lock() {
            st.select_note(note_str, &disk_content);
            if !st.active_note_icon.is_empty() {
                icon_opt = Some(st.active_note_icon.clone());
            } else if is_membrane {
                icon_opt = Some(kind.default_icon().to_string());
            } else if is_grafo {
                icon_opt = Some("🕸️".to_string());
            }
        }

        if is_grafo {
            if let Ok(gm) = grimoire_arc.lock() {
                if let Some(active) = gm.active_grimoire() {
                    let full_path = active.path.join(note_str);
                    if let Ok(mut gc) = graph_arc.lock() {
                        if let Err(e) = gc.load_from_grafo_file(&full_path) {
                            tracing::warn!("Falha ao carregar grafo {}: {}", full_path.display(), e);
                        }
                    }
                }
            }
            if let Ok(mut agr) = active_grafo_rel.lock() {
                *agr = Some(note_str.to_string());
            }
        } else if is_membrane {
            if let Ok(gm) = grimoire_arc.lock() {
                if let Some(active) = gm.active_grimoire() {
                    let full_path = active.path.join(note_str);
                    if let Ok(mut cc) = canvas_arc.lock() {
                        if let Err(e) = cc.load_from_file(&full_path) {
                            tracing::warn!("Falha ao carregar membrana {}: {}", full_path.display(), e);
                        }
                    }
                }
            }
        }

        if let Ok(mut ed) = editor_arc.lock() {
            ed.note_path = note_str.to_string();
            ed.note_title = title.clone();
            ed.set_content(&disk_content);
        }

        if let Ok(mut tm) = tab_arc.lock() {
            tm.open_note_with_icon(note_str, &title, icon_opt.clone());
            if let Some(w) = app_weak.upgrade() {
                w.set_is_graph_view(is_grafo);
                w.set_is_canvas_view(is_membrane);
                w.set_active_note_title(title.as_str().into());
                w.set_active_note_icon(icon_opt.as_deref().unwrap_or("").into());
                w.set_active_note_content(disk_content.as_str().into());
                w.set_can_go_back(tm.history.can_go_back());
                w.set_can_go_forward(tm.history.can_go_forward());

                let tabs = to_slint_tabs(tm.active_pane());
                w.set_tabs(ModelRc::new(VecModel::from(tabs)));

                if is_grafo {
                    if let Ok(mut gc) = graph_arc.lock() {
                        w.set_graph_nodes(ModelRc::new(VecModel::from(to_slint_graph_nodes(&gc.get_visual_nodes(400.0, 300.0)))));
                        w.set_graph_edges(ModelRc::new(VecModel::from(to_slint_graph_edges(&gc.get_visual_edges(400.0, 300.0)))));
                    }
                } else if is_membrane {
                    if let Ok(cc) = canvas_arc.lock() {
                        let (nodes, edges) = cc.to_visual_models();
                        w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                        w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                        w.set_canvas_zoom_level(cc.zoom);
                        w.set_canvas_node_count(cc.canvas_data.node_count() as i32);
                        w.set_canvas_edge_count(cc.canvas_data.edge_count() as i32);
                    }
                } else if let Ok(ed) = editor_arc.lock() {
                    let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                    w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                    w.set_word_count(ed.word_count() as i32);
                    w.set_char_count(ed.char_count() as i32);
                }

                if let Ok(st) = state_arc.lock() {
                    let items = to_slint_tree(&st.visible_tree_items());
                    w.set_file_tree(ModelRc::new(VecModel::from(items)));
                }
            }
        }
    }

    // Render inicial do DocumentEditor contínuo + Callbacks de interação estilo Word
    render_doc_surface(&app_weak, &doc_editor_arc, &theme_arc);

    {
        let app_weak = app_weak.clone();
        let doc_editor_arc = Arc::clone(&doc_editor_arc);
        let theme_arc = Arc::clone(&theme_arc);
        app.on_doc_viewport_resized(move |w_px, h_px| {
            if let Ok(mut doc) = doc_editor_arc.lock() {
                doc.set_viewport(w_px, h_px);
            }
            render_doc_surface(&app_weak, &doc_editor_arc, &theme_arc);
        });
    }

    {
        let app_weak = app_weak.clone();
        let doc_editor_arc = Arc::clone(&doc_editor_arc);
        let theme_arc = Arc::clone(&theme_arc);
        app.on_doc_pointer_down(move |x, y, shift| {
            if let Ok(mut doc) = doc_editor_arc.lock() {
                doc.handle_pointer_down(x, y, shift);
            }
            render_doc_surface(&app_weak, &doc_editor_arc, &theme_arc);
        });
    }

    {
        let app_weak = app_weak.clone();
        let doc_editor_arc = Arc::clone(&doc_editor_arc);
        let theme_arc = Arc::clone(&theme_arc);
        app.on_doc_pointer_moved(move |x, y| {
            if let Ok(mut doc) = doc_editor_arc.lock() {
                doc.handle_pointer_move(x, y);
            }
            render_doc_surface(&app_weak, &doc_editor_arc, &theme_arc);
        });
    }

    {
        let app_weak = app_weak.clone();
        let doc_editor_arc = Arc::clone(&doc_editor_arc);
        let theme_arc = Arc::clone(&theme_arc);
        app.on_doc_scrolled(move |delta_y| {
            if let Ok(mut doc) = doc_editor_arc.lock() {
                doc.scroll_by(delta_y);
            }
            render_doc_surface(&app_weak, &doc_editor_arc, &theme_arc);
        });
    }

    {
        let app_weak = app_weak.clone();
        let doc_editor_arc = Arc::clone(&doc_editor_arc);
        let theme_arc = Arc::clone(&theme_arc);
        let editor_arc = Arc::clone(&editor_arc);
        let state_arc = Arc::clone(&state_arc);
        let tab_arc = Arc::clone(&tab_arc);
        let dirty_since = Arc::clone(&dirty_since);

        app.on_doc_key_pressed(move |key_text, ctrl, shift, alt| {
            let outcome = if let Ok(mut doc) = doc_editor_arc.lock() {
                doc.handle_key_event(key_text.as_str(), ctrl, shift, alt)
            } else {
                DocumentKeyOutcome::Ignored
            };

            let mut modified = false;
            match outcome {
                DocumentKeyOutcome::Modified => modified = true,
                DocumentKeyOutcome::Copy(txt) => {
                    let _ = runtime::copy_to_clipboard(&txt);
                }
                DocumentKeyOutcome::Cut(txt) => {
                    let _ = runtime::copy_to_clipboard(&txt);
                    modified = true;
                }
                DocumentKeyOutcome::PasteRequested => {
                    if let Ok(pasted) = runtime::paste_from_clipboard() {
                        if let Ok(mut doc) = doc_editor_arc.lock() {
                            doc.insert_text(&pasted);
                        }
                        modified = true;
                    }
                }
                DocumentKeyOutcome::CursorMoved => {}
                DocumentKeyOutcome::Ignored => return,
            }

            if modified {
                let full = doc_editor_arc
                    .lock()
                    .map(|d| d.text())
                    .unwrap_or_default();
                if let Ok(mut ed) = editor_arc.lock() {
                    ed.set_content(&full);
                    let words = ed.word_count();
                    let chars = ed.char_count();
                    if let Some(w) = app_weak.upgrade() {
                        w.set_word_count(words as i32);
                        w.set_char_count(chars as i32);
                        w.set_active_note_content(full.as_str().into());
                    }
                }
                if let Ok(mut st) = state_arc.lock() {
                    st.active_note_content = full;
                }
                if let Ok(mut tm) = tab_arc.lock() {
                    if let Some(tab) = tm.active_pane_mut().active_tab_mut() {
                        tab.is_modified = true;
                    }
                    if let Some(w) = app_weak.upgrade() {
                        w.set_tabs(ModelRc::new(VecModel::from(to_slint_tabs(tm.active_pane()))));
                    }
                }
                if let Ok(mut ds) = dirty_since.lock() {
                    *ds = Some(std::time::Instant::now());
                }
            }

            render_doc_surface(&app_weak, &doc_editor_arc, &theme_arc);
        });
    }

    // Timer de Auto-Save (grava no disco após ~900ms de inatividade na digitação)
    let autosave_timer = slint::Timer::default();
    {
        let app_weak = app_weak.clone();
        let grimoire_arc = Arc::clone(&grimoire_arc);
        let editor_arc = Arc::clone(&editor_arc);
        let tab_arc = Arc::clone(&tab_arc);
        let dirty_since = Arc::clone(&dirty_since);
        autosave_timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(400),
            move || {
                let should_save = dirty_since
                    .lock()
                    .ok()
                    .and_then(|d| *d)
                    .map(|t| t.elapsed() >= std::time::Duration::from_millis(900))
                    .unwrap_or(false);
                if should_save {
                    save_active_note_to_disk(
                        &app_weak,
                        &grimoire_arc,
                        &editor_arc,
                        &tab_arc,
                        &dirty_since,
                    );
                }
            },
        );
    }


    // Callback: Alternar Tema Místico em Tempo Real (Ctrl+Shift+T ou clique na StatusBar)
    {
        let app_weak = app_weak.clone();
        let theme_arc = Arc::clone(&theme_arc);
        let doc_editor_arc = Arc::clone(&doc_editor_arc);
        app.on_cycle_theme(move || {
            if let Ok(mut tm) = theme_arc.lock() {
                let next = tm.cycle_next().clone();
                info!("Tema alternado com sucesso para: {} ({})", next.name, next.description);

                if let Some(w) = app_weak.upgrade() {
                    apply_theme_to_slint(&w, &next);
                    w.set_settings_theme_name(next.name.as_str().into());
                }
            }
            render_doc_surface(&app_weak, &doc_editor_arc, &theme_arc);
        });
    }

    // Callback: Alternar Visualização do Grafo de Conhecimento (Ctrl+G)
    {
        let app_weak = app_weak.clone();
        let graph_arc = Arc::clone(&graph_arc);
        app.on_toggle_graph_view(move || {
            if let Some(w) = app_weak.upgrade() {
                let current = w.get_is_graph_view();
                let next = !current;
                w.set_is_graph_view(next);

                if next {
                    w.set_is_canvas_view(false);
                    if let Ok(mut gc) = graph_arc.lock() {
                        gc.wake_up();
                        for _ in 0..20 {
                            gc.step();
                        }
                        let nodes = to_slint_graph_nodes(&gc.get_visual_nodes(400.0, 300.0));
                        let edges = to_slint_graph_edges(&gc.get_visual_edges(400.0, 300.0));
                        w.set_graph_nodes(ModelRc::new(VecModel::from(nodes)));
                        w.set_graph_edges(ModelRc::new(VecModel::from(edges)));
                        w.set_graph_is_sleeping(gc.is_sleeping());
                    }
                }
            }
        });
    }

    // Callback: Clique em nó do Grafo (Seleciona nó para edição, cor, arestas ou pin)
    {
        let app_weak = app_weak.clone();
        app.on_graph_node_clicked(move |node_id| {
            if let Some(w) = app_weak.upgrade() {
                w.set_graph_selected_node_id(node_id.clone());
            }
        });
    }

    // Callback: Arrastar nó do Grafo com o mouse aplicando deltas
    {
        let app_weak = app_weak.clone();
        let graph_arc = Arc::clone(&graph_arc);
        app.on_graph_node_dragged(move |id, dx, dy| {
            if let Ok(mut gc) = graph_arc.lock() {
                gc.drag_node(id.as_str(), dx, dy);
                gc.wake_up();
                gc.step();

                if let Some(w) = app_weak.upgrade() {
                    let nodes = to_slint_graph_nodes(&gc.get_visual_nodes(400.0, 300.0));
                    let edges = to_slint_graph_edges(&gc.get_visual_edges(400.0, 300.0));
                    w.set_graph_nodes(ModelRc::new(VecModel::from(nodes)));
                    w.set_graph_edges(ModelRc::new(VecModel::from(edges)));
                    w.set_graph_is_sleeping(gc.is_sleeping());
                }
            }
        });
    }

    // Callback: Soltar nó do Grafo
    {
        let graph_arc = Arc::clone(&graph_arc);
        app.on_graph_node_released(move |_id| {
            if let Ok(mut gc) = graph_arc.lock() {
                gc.wake_up();
            }
        });
    }

    // Callback: Pointer Down no canvas do Grafo (hit-test unificado sem perder mouse grab)
    {
        let graph_arc = Arc::clone(&graph_arc);
        app.on_graph_canvas_pointer_down(move |x, y| {
            if let Ok(mut gc) = graph_arc.lock() {
                gc.handle_pointer_down(x, y, 400.0, 300.0);
            }
        });
    }

    // Callback: Pointer Moved no canvas do Grafo (arraste fluido de nó ou pan da câmera)
    {
        let app_weak = app_weak.clone();
        let graph_arc = Arc::clone(&graph_arc);
        app.on_graph_canvas_pointer_moved(move |dx, dy| {
            if let Ok(mut gc) = graph_arc.lock() {
                let moved_node = gc.handle_pointer_move(dx, dy);
                if let Some(w) = app_weak.upgrade() {
                    let nodes = to_slint_graph_nodes(&gc.get_visual_nodes(400.0, 300.0));
                    let edges = to_slint_graph_edges(&gc.get_visual_edges(400.0, 300.0));
                    w.set_graph_nodes(ModelRc::new(VecModel::from(nodes)));
                    w.set_graph_edges(ModelRc::new(VecModel::from(edges)));
                    if moved_node {
                        w.set_graph_is_sleeping(gc.is_sleeping());
                    }
                }
            }
        });
    }

    // Callback: Pointer Up no canvas do Grafo
    {
        let graph_arc = Arc::clone(&graph_arc);
        app.on_graph_canvas_pointer_up(move || {
            if let Ok(mut gc) = graph_arc.lock() {
                gc.handle_pointer_up();
            }
        });
    }

    // Callback: Click no canvas do Grafo (seleção, conexão e desmarcação)
    {
        let app_weak = app_weak.clone();
        let graph_arc = Arc::clone(&graph_arc);
        app.on_graph_canvas_clicked(move |x, y| {
            if let Ok(mut gc) = graph_arc.lock() {
                let clicked_node = gc.find_node_at(x, y, 400.0, 300.0);
                if let Some(w) = app_weak.upgrade() {
                    let connecting_source = w.get_graph_connecting_source_id();
                    if let Some(ref node_id) = clicked_node {
                        if !connecting_source.is_empty() {
                            if connecting_source != node_id.as_str() {
                                gc.connect_nodes(connecting_source.as_str(), node_id.as_str());
                                gc.wake_up();
                                gc.step();
                                let nodes = to_slint_graph_nodes(&gc.get_visual_nodes(400.0, 300.0));
                                let edges = to_slint_graph_edges(&gc.get_visual_edges(400.0, 300.0));
                                w.set_graph_nodes(ModelRc::new(VecModel::from(nodes)));
                                w.set_graph_edges(ModelRc::new(VecModel::from(edges)));
                            }
                            w.set_graph_connecting_source_id("".into());
                        } else {
                            w.set_graph_selected_node_id(node_id.as_str().into());
                        }
                    } else {
                        w.set_graph_selected_node_id("".into());
                        w.set_graph_connecting_source_id("".into());
                    }
                }
            }
        });
    }

    // Callback: Pan (arrasto do fundo da tela do Grafo)
    {
        let app_weak = app_weak.clone();
        let graph_arc = Arc::clone(&graph_arc);
        app.on_graph_panned(move |dx, dy| {
            if let Ok(mut gc) = graph_arc.lock() {
                gc.pan(dx, dy);
                if let Some(w) = app_weak.upgrade() {
                    let nodes = to_slint_graph_nodes(&gc.get_visual_nodes(400.0, 300.0));
                    let edges = to_slint_graph_edges(&gc.get_visual_edges(400.0, 300.0));
                    w.set_graph_nodes(ModelRc::new(VecModel::from(nodes)));
                    w.set_graph_edges(ModelRc::new(VecModel::from(edges)));
                }
            }
        });
    }

    // Callback: Reorganizar / Reiniciar física
    {
        let app_weak = app_weak.clone();
        let graph_arc = Arc::clone(&graph_arc);
        app.on_graph_restart_physics(move || {
            if let Ok(mut gc) = graph_arc.lock() {
                gc.wake_up();
                for _ in 0..20 {
                    gc.step();
                }
                if let Some(w) = app_weak.upgrade() {
                    let nodes = to_slint_graph_nodes(&gc.get_visual_nodes(400.0, 300.0));
                    let edges = to_slint_graph_edges(&gc.get_visual_edges(400.0, 300.0));
                    w.set_graph_nodes(ModelRc::new(VecModel::from(nodes)));
                    w.set_graph_edges(ModelRc::new(VecModel::from(edges)));
                    w.set_graph_is_sleeping(gc.is_sleeping());
                }
            }
        });
    }

    // Callback: Alternar filtro de órfãos
    {
        let app_weak = app_weak.clone();
        let graph_arc = Arc::clone(&graph_arc);
        app.on_graph_toggle_hide_orphans(move || {
            if let Ok(mut gc) = graph_arc.lock() {
                let mut filter = gc.filter_config.clone();
                filter.hide_orphans = !filter.hide_orphans;
                let hide = filter.hide_orphans;
                gc.update_filters(filter);

                if let Some(w) = app_weak.upgrade() {
                    w.set_graph_hide_orphans(hide);
                    let nodes = to_slint_graph_nodes(&gc.get_visual_nodes(400.0, 300.0));
                    let edges = to_slint_graph_edges(&gc.get_visual_edges(400.0, 300.0));
                    w.set_graph_nodes(ModelRc::new(VecModel::from(nodes)));
                    w.set_graph_edges(ModelRc::new(VecModel::from(edges)));
                }
            }
        });
    }

    // Callback: Alternar filtro de notas não resolvidas (fantasmas)
    {
        let app_weak = app_weak.clone();
        let graph_arc = Arc::clone(&graph_arc);
        app.on_graph_toggle_hide_unresolved(move || {
            if let Ok(mut gc) = graph_arc.lock() {
                let mut filter = gc.filter_config.clone();
                filter.hide_unresolved = !filter.hide_unresolved;
                let hide = filter.hide_unresolved;
                gc.update_filters(filter);

                if let Some(w) = app_weak.upgrade() {
                    w.set_graph_hide_unresolved(hide);
                    let nodes = to_slint_graph_nodes(&gc.get_visual_nodes(400.0, 300.0));
                    let edges = to_slint_graph_edges(&gc.get_visual_edges(400.0, 300.0));
                    w.set_graph_nodes(ModelRc::new(VecModel::from(nodes)));
                    w.set_graph_edges(ModelRc::new(VecModel::from(edges)));
                }
            }
        });
    }

    // Callback: Zoom In do Grafo
    {
        let app_weak = app_weak.clone();
        let graph_arc = Arc::clone(&graph_arc);
        app.on_graph_zoom_in(move || {
            if let Ok(mut gc) = graph_arc.lock() {
                gc.zoom_in();
                if let Some(w) = app_weak.upgrade() {
                    let nodes = to_slint_graph_nodes(&gc.get_visual_nodes(400.0, 300.0));
                    let edges = to_slint_graph_edges(&gc.get_visual_edges(400.0, 300.0));
                    w.set_graph_nodes(ModelRc::new(VecModel::from(nodes)));
                    w.set_graph_edges(ModelRc::new(VecModel::from(edges)));
                }
            }
        });
    }

    // Callback: Zoom Out do Grafo
    {
        let app_weak = app_weak.clone();
        let graph_arc = Arc::clone(&graph_arc);
        app.on_graph_zoom_out(move || {
            if let Ok(mut gc) = graph_arc.lock() {
                gc.zoom_out();
                if let Some(w) = app_weak.upgrade() {
                    let nodes = to_slint_graph_nodes(&gc.get_visual_nodes(400.0, 300.0));
                    let edges = to_slint_graph_edges(&gc.get_visual_edges(400.0, 300.0));
                    w.set_graph_nodes(ModelRc::new(VecModel::from(nodes)));
                    w.set_graph_edges(ModelRc::new(VecModel::from(edges)));
                }
            }
        });
    }

    // Callback: Zoom Reset (100%)
    {
        let app_weak = app_weak.clone();
        let graph_arc = Arc::clone(&graph_arc);
        app.on_graph_zoom_reset(move || {
            if let Ok(mut gc) = graph_arc.lock() {
                gc.zoom_reset();
                if let Some(w) = app_weak.upgrade() {
                    let nodes = to_slint_graph_nodes(&gc.get_visual_nodes(400.0, 300.0));
                    let edges = to_slint_graph_edges(&gc.get_visual_edges(400.0, 300.0));
                    w.set_graph_nodes(ModelRc::new(VecModel::from(nodes)));
                    w.set_graph_edges(ModelRc::new(VecModel::from(edges)));
                }
            }
        });
    }

    // Callback: Desafixar nó do Grafo
    {
        let app_weak = app_weak.clone();
        let graph_arc = Arc::clone(&graph_arc);
        app.on_graph_unpin_node_requested(move |id| {
            if let Ok(mut gc) = graph_arc.lock() {
                gc.unpin_node(id.as_str());
                gc.wake_up();
                for _ in 0..15 {
                    gc.step();
                }
                if let Some(w) = app_weak.upgrade() {
                    let nodes = to_slint_graph_nodes(&gc.get_visual_nodes(400.0, 300.0));
                    let edges = to_slint_graph_edges(&gc.get_visual_edges(400.0, 300.0));
                    w.set_graph_nodes(ModelRc::new(VecModel::from(nodes)));
                    w.set_graph_edges(ModelRc::new(VecModel::from(edges)));
                    w.set_graph_is_sleeping(gc.is_sleeping());
                }
            }
        });
    }

    // Callback: Adicionar novo nó ao Grafo
    {
        let app_weak = app_weak.clone();
        let graph_arc = Arc::clone(&graph_arc);
        app.on_graph_add_node_requested(move || {
            if let Ok(mut gc) = graph_arc.lock() {
                let count = gc.full_graph.node_count() + 1;
                let id = format!("Conceito_{}", count);
                let label = format!("Novo Conceito {}", count);
                gc.add_custom_node(&id, &label, NodeType::Note);
                gc.wake_up();
                for _ in 0..15 {
                    gc.step();
                }
                if let Some(w) = app_weak.upgrade() {
                    w.set_graph_selected_node_id(id.into());
                    let nodes = to_slint_graph_nodes(&gc.get_visual_nodes(400.0, 300.0));
                    let edges = to_slint_graph_edges(&gc.get_visual_edges(400.0, 300.0));
                    w.set_graph_nodes(ModelRc::new(VecModel::from(nodes)));
                    w.set_graph_edges(ModelRc::new(VecModel::from(edges)));
                    w.set_graph_is_sleeping(gc.is_sleeping());
                }
            }
        });
    }

    // Callback: Excluir nó selecionado do Grafo
    {
        let app_weak = app_weak.clone();
        let graph_arc = Arc::clone(&graph_arc);
        app.on_graph_delete_node_requested(move |id| {
            if let Ok(mut gc) = graph_arc.lock() {
                gc.remove_node(id.as_str());
                gc.wake_up();
                for _ in 0..15 {
                    gc.step();
                }
                if let Some(w) = app_weak.upgrade() {
                    w.set_graph_selected_node_id("".into());
                    let nodes = to_slint_graph_nodes(&gc.get_visual_nodes(400.0, 300.0));
                    let edges = to_slint_graph_edges(&gc.get_visual_edges(400.0, 300.0));
                    w.set_graph_nodes(ModelRc::new(VecModel::from(nodes)));
                    w.set_graph_edges(ModelRc::new(VecModel::from(edges)));
                    w.set_graph_is_sleeping(gc.is_sleeping());
                }
            }
        });
    }

    // Callback: Conectar dois nós através de uma aresta
    {
        let app_weak = app_weak.clone();
        let graph_arc = Arc::clone(&graph_arc);
        app.on_graph_connect_nodes_requested(move |src, tgt| {
            if let Ok(mut gc) = graph_arc.lock() {
                gc.connect_nodes(src.as_str(), tgt.as_str());
                gc.wake_up();
                for _ in 0..15 {
                    gc.step();
                }
                if let Some(w) = app_weak.upgrade() {
                    let nodes = to_slint_graph_nodes(&gc.get_visual_nodes(400.0, 300.0));
                    let edges = to_slint_graph_edges(&gc.get_visual_edges(400.0, 300.0));
                    w.set_graph_nodes(ModelRc::new(VecModel::from(nodes)));
                    w.set_graph_edges(ModelRc::new(VecModel::from(edges)));
                    w.set_graph_is_sleeping(gc.is_sleeping());
                }
            }
        });
    }

    // Callback: Alterar cor do disco do nó selecionado
    {
        let app_weak = app_weak.clone();
        let graph_arc = Arc::clone(&graph_arc);
        app.on_graph_set_node_color_requested(move |id, color_hex| {
            if let Ok(mut gc) = graph_arc.lock() {
                gc.set_node_color(id.as_str(), color_hex.as_str());
                if let Some(w) = app_weak.upgrade() {
                    let nodes = to_slint_graph_nodes(&gc.get_visual_nodes(400.0, 300.0));
                    w.set_graph_nodes(ModelRc::new(VecModel::from(nodes)));
                }
            }
        });
    }

    // Callback: Ajustar raio/tamanho do disco do nó selecionado
    {
        let app_weak = app_weak.clone();
        let graph_arc = Arc::clone(&graph_arc);
        app.on_graph_adjust_node_radius_requested(move |id, delta| {
            if let Ok(mut gc) = graph_arc.lock() {
                gc.adjust_node_radius(id.as_str(), delta);
                if let Some(w) = app_weak.upgrade() {
                    let nodes = to_slint_graph_nodes(&gc.get_visual_nodes(400.0, 300.0));
                    w.set_graph_nodes(ModelRc::new(VecModel::from(nodes)));
                }
            }
        });
    }

    // Callback: Salvar Grafo em arquivo `.grafo` no Grimório
    {
        let app_weak = app_weak.clone();
        let graph_arc = Arc::clone(&graph_arc);
        let state_arc = Arc::clone(&state_arc);
        let active_grafo_rel = Arc::clone(&active_grafo_rel);
        app.on_graph_save_grafo_requested(move || {
            let target_rel = active_grafo_rel
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .unwrap_or_else(|| "universo.grafo".to_string());
            if let Ok(gc) = graph_arc.lock() {
                if let Ok(st) = state_arc.lock() {
                    let path = std::path::PathBuf::from(&st.vault_path).join(&target_rel);
                    let _ = gc.save_to_grafo_file(&path);
                }
                if let Some(w) = app_weak.upgrade() {
                    w.set_sync_status(format!("Grafo salvo em {target_rel}").into());
                }
            }
        });
    }

    // Callback: Alternar Visualização do Canvas 2D Infinito (Ctrl+K)
    {
        let app_weak = app_weak.clone();
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_toggle_canvas_view(move || {
            if let Some(w) = app_weak.upgrade() {
                let current = w.get_is_canvas_view();
                let next = !current;
                w.set_is_canvas_view(next);
                if next {
                    w.set_is_graph_view(false);
                    if let Ok(cc) = canvas_arc.lock() {
                        let (nodes, edges) = cc.to_visual_models();
                        w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                        w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                        w.set_canvas_zoom_level(cc.zoom);
                        w.set_canvas_node_count(cc.canvas_data.node_count() as i32);
                        w.set_canvas_edge_count(cc.canvas_data.edge_count() as i32);
                    }
                }
            }
        });
    }

    // Callback: Seleção de nó no Canvas
    {
        let app_weak = app_weak.clone();
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_canvas_node_clicked(move |node_id| {
            if let Ok(mut cc) = canvas_arc.lock() {
                cc.select_node(node_id.as_str());
                if let Some(w) = app_weak.upgrade() {
                    let sel_id: slint::SharedString = cc.selected_node_id.as_deref().unwrap_or("").into();
                    w.set_canvas_selected_node_id(sel_id);
                    let (nodes, _) = cc.to_visual_models();
                    w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                }
            }
        });
    }

    // Callback: Arraste de nó no Canvas (60 FPS contínuo em memória sem bloqueio de I/O)
    {
        let app_weak = app_weak.clone();
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_canvas_node_dragged(move |node_id, dx, dy| {
            if let Ok(mut cc) = canvas_arc.lock() {
                cc.move_node(node_id.as_str(), dx, dy);
                if let Some(w) = app_weak.upgrade() {
                    let (nodes, edges) = cc.to_visual_models();
                    w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                    w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                }
            }
        });
    }

    // Callback: Término de arraste de nó no Canvas (gravação atômica em disco)
    {
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_canvas_node_released(move |_node_id| {
            if let Ok(mut cc) = canvas_arc.lock() {
                let _ = cc.save_to_disk();
            }
        });
    }

    // Callback: Pointer Down no Canvas da Membrana (hit-test unificado sem perda de mouse grab)
    {
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_canvas_pointer_down(move |x, y| {
            if let Ok(mut cc) = canvas_arc.lock() {
                cc.handle_pointer_down(x, y);
            }
        });
    }

    // Callback: Pointer Moved no Canvas da Membrana (arraste fluido de cartão ou pan do canvas a 60 FPS)
    {
        let app_weak = app_weak.clone();
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_canvas_pointer_moved(move |dx, dy| {
            if let Ok(mut cc) = canvas_arc.lock() {
                let _moved = cc.handle_pointer_move(dx, dy);
                if let Some(w) = app_weak.upgrade() {
                    let (nodes, edges) = cc.to_visual_models();
                    w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                    w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                }
            }
        });
    }

    // Callback: Pointer Up no Canvas da Membrana (gravação atômica em disco ao soltar)
    {
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_canvas_pointer_up(move || {
            if let Ok(mut cc) = canvas_arc.lock() {
                if let Some(_released_id) = cc.handle_pointer_up() {
                    let _ = cc.save_to_disk();
                }
            }
        });
    }

    // Callback: Click no Canvas da Membrana (seleção, conexão de cartões ou desmarcação)
    {
        let app_weak = app_weak.clone();
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_canvas_clicked(move |x, y| {
            if let Ok(mut cc) = canvas_arc.lock() {
                let clicked_card = cc.find_node_at(x, y);
                if let Some(w) = app_weak.upgrade() {
                    let connecting_source = w.get_canvas_connecting_source_id();
                    if let Some(ref card_id) = clicked_card {
                        if !connecting_source.is_empty() {
                            if connecting_source != card_id.as_str() {
                                cc.connect_cards(connecting_source.as_str(), card_id.as_str());
                                let _ = cc.save_to_disk();
                                let (nodes, edges) = cc.to_visual_models();
                                w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                                w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                            }
                            w.set_canvas_connecting_source_id("".into());
                        } else {
                            cc.select_node(card_id);
                            w.set_canvas_selected_node_id(card_id.as_str().into());
                            let (nodes, edges) = cc.to_visual_models();
                            w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                            w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                        }
                    } else {
                        cc.select_node("");
                        w.set_canvas_selected_node_id("".into());
                        w.set_canvas_connecting_source_id("".into());
                        let (nodes, edges) = cc.to_visual_models();
                        w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                        w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                    }
                }
            }
        });
    }

    // Callback: Iniciar edição in-place de nó de texto na Membrana
    {
        let app_weak = app_weak.clone();
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_canvas_node_edit_started(move |node_id| {
            if let Ok(mut cc) = canvas_arc.lock() {
                cc.start_editing_node(node_id.as_str());
                if let Some(w) = app_weak.upgrade() {
                    let (nodes, edges) = cc.to_visual_models();
                    w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                    w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                }
            }
        });
    }

    // Callback: Aplicar texto editado no nó e persistir no disco
    {
        let app_weak = app_weak.clone();
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_canvas_node_edit_applied(move |node_id, new_text| {
            if let Ok(mut cc) = canvas_arc.lock() {
                if cc.apply_node_edit(node_id.as_str(), new_text.as_str()) {
                    let _ = cc.save_to_disk();
                }
                if let Some(w) = app_weak.upgrade() {
                    let (nodes, edges) = cc.to_visual_models();
                    w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                    w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                }
            }
        });
    }

    // Callback: Cancelar edição in-place de nó
    {
        let app_weak = app_weak.clone();
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_canvas_node_edit_cancelled(move |_node_id| {
            if let Ok(mut cc) = canvas_arc.lock() {
                cc.cancel_editing_node();
                if let Some(w) = app_weak.upgrade() {
                    let (nodes, edges) = cc.to_visual_models();
                    w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                    w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                }
            }
        });
    }

    // Callback: Duplo clique em nó (abre nota vinculada no editor)
    {
        let app_weak = app_weak.clone();
        let canvas_arc = Arc::clone(&canvas_arc);
        let tab_arc = Arc::clone(&tab_arc);
        let editor_arc = Arc::clone(&editor_arc);
        let state_arc = Arc::clone(&state_arc);

        app.on_canvas_node_double_clicked(move |node_id| {
            let mut file_to_open: Option<String> = None;
            if let Ok(cc) = canvas_arc.lock() {
                if let Some(node) = cc.canvas_data.get_node(node_id.as_str()) {
                    if let gnosis_core::canvas::CanvasNode::File(f) = node {
                        file_to_open = Some(f.file.clone());
                    }
                }
            }

            if let Some(path) = file_to_open {
                let title = path.rsplit('/').next().unwrap_or(&path).trim_end_matches(".md");
                let content = format!("# {}\n\nNota aberta a partir do Canvas 2D.", title);

                let mut icon_opt: Option<String> = None;
                if let Ok(mut st) = state_arc.lock() {
                    st.select_note(&path, &content);
                    if !st.active_note_icon.is_empty() {
                        icon_opt = Some(st.active_note_icon.clone());
                    }
                }
                if let Ok(mut tm) = tab_arc.lock() {
                    tm.open_note_with_icon(&path, title, icon_opt.clone());
                }
                if let Ok(mut ed) = editor_arc.lock() {
                    ed.set_content(&content);
                }

                if let Some(w) = app_weak.upgrade() {
                    w.set_is_canvas_view(false);
                    w.set_active_note_title(title.into());
                    w.set_active_note_icon(icon_opt.as_deref().unwrap_or("").into());
                    w.set_active_note_content(content.as_str().into());
                    if let Ok(tm) = tab_arc.lock() {
                        let tabs = to_slint_tabs(tm.active_pane());
                        w.set_tabs(ModelRc::new(VecModel::from(tabs)));
                    }
                    if let Ok(ed) = editor_arc.lock() {
                        let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                        w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                    }
                }
            }
        });
    }

    // Callback: Pan no Canvas
    {
        let app_weak = app_weak.clone();
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_canvas_panned(move |dx, dy| {
            if let Ok(mut cc) = canvas_arc.lock() {
                cc.pan(dx, dy);
                if let Some(w) = app_weak.upgrade() {
                    let (nodes, edges) = cc.to_visual_models();
                    w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                    w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                }
            }
        });
    }

    // Callback: Zoom In do Canvas
    {
        let app_weak = app_weak.clone();
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_canvas_zoom_in(move || {
            if let Ok(mut cc) = canvas_arc.lock() {
                cc.zoom_in();
                if let Some(w) = app_weak.upgrade() {
                    let (nodes, edges) = cc.to_visual_models();
                    w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                    w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                    w.set_canvas_zoom_level(cc.zoom);
                }
            }
        });
    }

    // Callback: Zoom Out do Canvas
    {
        let app_weak = app_weak.clone();
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_canvas_zoom_out(move || {
            if let Ok(mut cc) = canvas_arc.lock() {
                cc.zoom_out();
                if let Some(w) = app_weak.upgrade() {
                    let (nodes, edges) = cc.to_visual_models();
                    w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                    w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                    w.set_canvas_zoom_level(cc.zoom);
                }
            }
        });
    }

    // Callback: Reset Zoom do Canvas (1:1)
    {
        let app_weak = app_weak.clone();
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_canvas_zoom_reset(move || {
            if let Ok(mut cc) = canvas_arc.lock() {
                cc.zoom_reset();
                if let Some(w) = app_weak.upgrade() {
                    let (nodes, edges) = cc.to_visual_models();
                    w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                    w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                    w.set_canvas_zoom_level(cc.zoom);
                }
            }
        });
    }

    // Callback: Enquadrar tudo (Fit All) no Canvas
    {
        let app_weak = app_weak.clone();
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_canvas_fit_all(move || {
            if let Ok(mut cc) = canvas_arc.lock() {
                cc.fit_all(800.0, 600.0);
                if let Some(w) = app_weak.upgrade() {
                    let (nodes, edges) = cc.to_visual_models();
                    w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                    w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                    w.set_canvas_zoom_level(cc.zoom);
                }
            }
        });
    }

    // Callback: Adicionar Cartão de Texto no Canvas
    {
        let app_weak = app_weak.clone();
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_canvas_add_text_requested(move || {
            if let Ok(mut cc) = canvas_arc.lock() {
                let id = cc.add_text_card("Nova anotação de ideia no Canvas...");
                let _ = cc.save_to_disk();
                if let Some(w) = app_weak.upgrade() {
                    let (nodes, edges) = cc.to_visual_models();
                    w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                    w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                    w.set_canvas_node_count(cc.canvas_data.node_count() as i32);
                    w.set_canvas_selected_node_id(id.into());
                }
            }
        });
    }

    // Callback: Adicionar Cartão de Nota do Vault no Canvas
    {
        let app_weak = app_weak.clone();
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_canvas_add_note_requested(move || {
            if let Ok(mut cc) = canvas_arc.lock() {
                let id = cc.add_file_card("01_Projetos/Rust/Gnosis Core.md");
                let _ = cc.save_to_disk();
                if let Some(w) = app_weak.upgrade() {
                    let (nodes, edges) = cc.to_visual_models();
                    w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                    w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                    w.set_canvas_node_count(cc.canvas_data.node_count() as i32);
                    w.set_canvas_selected_node_id(id.into());
                }
            }
        });
    }

    // Callback: Excluir Nó Selecionado no Canvas
    {
        let app_weak = app_weak.clone();
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_canvas_delete_selected_requested(move || {
            if let Ok(mut cc) = canvas_arc.lock() {
                cc.delete_selected();
                let _ = cc.save_to_disk();
                if let Some(w) = app_weak.upgrade() {
                    let (nodes, edges) = cc.to_visual_models();
                    w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                    w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                    w.set_canvas_node_count(cc.canvas_data.node_count() as i32);
                    w.set_canvas_edge_count(cc.canvas_data.edge_count() as i32);
                    w.set_canvas_selected_node_id("".into());
                }
            }
        });
    }

    // Callback: Conectar dois cartões na Membrana
    {
        let app_weak = app_weak.clone();
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_canvas_connect_cards_requested(move |from_id, to_id| {
            if let Ok(mut cc) = canvas_arc.lock() {
                cc.connect_cards(from_id.as_str(), to_id.as_str());
                let _ = cc.save_to_disk();
                if let Some(w) = app_weak.upgrade() {
                    let (nodes, edges) = cc.to_visual_models();
                    w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                    w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                    w.set_canvas_node_count(cc.canvas_data.node_count() as i32);
                    w.set_canvas_edge_count(cc.canvas_data.edge_count() as i32);
                }
            }
        });
    }

    // Callback: Alternar modo de Edição / Leitura (Ctrl+E)
    {
        let app_weak = app_weak.clone();
        let editor_arc = Arc::clone(&editor_arc);
        app.on_toggle_editor_mode(move || {
            if let Ok(mut ed) = editor_arc.lock() {
                let mode = ed.toggle_mode();
                let is_edit = mode == EditorMode::Edit;
                let ast = to_slint_ast_blocks(&ed.generate_render_blocks());

                if let Some(w) = app_weak.upgrade() {
                    w.set_is_editing(is_edit);
                    w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                }
            }
        });
    }

    // Callback: Edição de texto ao vivo pelo usuário
    {
        let app_weak = app_weak.clone();
        let editor_arc = Arc::clone(&editor_arc);
        let tab_arc = Arc::clone(&tab_arc);
        let state_arc = Arc::clone(&state_arc);
        let dirty_since = Arc::clone(&dirty_since);
        app.on_note_text_edited(move |new_text| {
            if let Ok(mut ed) = editor_arc.lock() {
                ed.set_content(new_text.as_str());
                let words = ed.word_count();
                let chars = ed.char_count();

                if let Some(w) = app_weak.upgrade() {
                    w.set_word_count(words as i32);
                    w.set_char_count(chars as i32);
                }
            }

            if let Ok(mut st) = state_arc.lock() {
                st.active_note_content = new_text.to_string();
            }

            if let Ok(mut tm) = tab_arc.lock() {
                if let Some(tab) = tm.active_pane_mut().active_tab_mut() {
                    tab.is_modified = true;
                }
                if let Some(w) = app_weak.upgrade() {
                    let tabs = to_slint_tabs(tm.active_pane());
                    w.set_tabs(ModelRc::new(VecModel::from(tabs)));
                }
            }

            if let Ok(mut ds) = dirty_since.lock() {
                *ds = Some(std::time::Instant::now());
            }
        });
    }

    // Callback: Alternar checkbox de tarefa na visualização
    {
        let app_weak = app_weak.clone();
        let editor_arc = Arc::clone(&editor_arc);
        let state_arc = Arc::clone(&state_arc);
        let grimoire_arc = Arc::clone(&grimoire_arc);
        let tab_arc = Arc::clone(&tab_arc);
        let dirty_since = Arc::clone(&dirty_since);
        app.on_task_checkbox_toggled(move |id| {
            let mut changed = false;
            if let Ok(mut ed) = editor_arc.lock() {
                ed.toggle_task_checkbox(id as usize);
                let updated_content = ed.content();
                changed = true;
                if let Ok(mut st) = state_arc.lock() {
                    st.active_note_content = updated_content.clone();
                }
                let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                if let Some(w) = app_weak.upgrade() {
                    w.set_active_note_content(updated_content.as_str().into());
                    w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                }
            }
            if changed {
                save_active_note_to_disk(&app_weak, &grimoire_arc, &editor_arc, &tab_arc, &dirty_since);
            }
        });
    }

    // Callback: Clique em bloco de equação matemática (Ativa modo interativo estilo Word)
    {
        let app_weak = app_weak.clone();
        let editor_arc = Arc::clone(&editor_arc);
        app.on_math_clicked(move |idx| {
            if let Ok(mut ed) = editor_arc.lock() {
                ed.start_editing_math(idx as usize);
                let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                if let Some(w) = app_weak.upgrade() {
                    w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                }
            }
        });
    }

    // Callback: Aplicação de nova fórmula matemática editada (Shift+Enter ou clique em ✓)
    {
        let app_weak = app_weak.clone();
        let editor_arc = Arc::clone(&editor_arc);
        let state_arc = Arc::clone(&state_arc);
        let grimoire_arc = Arc::clone(&grimoire_arc);
        let tab_arc = Arc::clone(&tab_arc);
        let dirty_since = Arc::clone(&dirty_since);

        app.on_math_applied(move |idx, new_formula| {
            let mut changed = false;
            if let Ok(mut ed) = editor_arc.lock() {
                ed.apply_math_edit(idx as usize, new_formula.as_str());
                let updated_content = ed.content();
                changed = true;

                if let Ok(mut st) = state_arc.lock() {
                    st.active_note_content = updated_content.clone();
                }

                let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                if let Some(w) = app_weak.upgrade() {
                    w.set_active_note_content(updated_content.as_str().into());
                    w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                }
            }
            if changed {
                save_active_note_to_disk(&app_weak, &grimoire_arc, &editor_arc, &tab_arc, &dirty_since);
            }
        });
    }

    // Callback: Cancelar edição de equação matemática
    {
        let app_weak = app_weak.clone();
        let editor_arc = Arc::clone(&editor_arc);
        app.on_math_cancelled(move |_idx| {
            if let Ok(mut ed) = editor_arc.lock() {
                ed.cancel_editing_math();
                let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                if let Some(w) = app_weak.upgrade() {
                    w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                }
            }
        });
    }

    // Callback: Clique em bloco Markdown no Live Preview (H1-H6, Parágrafo, Callout, etc.)
    {
        let app_weak = app_weak.clone();
        let editor_arc = Arc::clone(&editor_arc);
        app.on_block_clicked(move |id| {
            if let Ok(mut ed) = editor_arc.lock() {
                ed.start_editing_block(id as usize);
                let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                if let Some(w) = app_weak.upgrade() {
                    w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                }
            }
        });
    }

    // Callback: Aplicação de edição in-place de bloco Markdown (Concluir)
    {
        let app_weak = app_weak.clone();
        let editor_arc = Arc::clone(&editor_arc);
        let state_arc = Arc::clone(&state_arc);
        let grimoire_arc = Arc::clone(&grimoire_arc);
        let tab_arc = Arc::clone(&tab_arc);
        let dirty_since = Arc::clone(&dirty_since);

        app.on_block_applied(move |id, new_text| {
            let mut changed = false;
            if let Ok(mut ed) = editor_arc.lock() {
                ed.apply_block_edit(id as usize, new_text.as_str());
                let updated_content = ed.content();
                let words = ed.word_count();
                let chars = ed.char_count();
                changed = true;

                if let Ok(mut st) = state_arc.lock() {
                    st.active_note_content = updated_content.clone();
                }

                let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                if let Some(w) = app_weak.upgrade() {
                    w.set_active_note_content(updated_content.as_str().into());
                    w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                    w.set_word_count(words as i32);
                    w.set_char_count(chars as i32);
                }
            }
            if changed {
                save_active_note_to_disk(&app_weak, &grimoire_arc, &editor_arc, &tab_arc, &dirty_since);
            }
        });
    }

    // Callback: Cancelar edição de bloco Markdown
    {
        let app_weak = app_weak.clone();
        let editor_arc = Arc::clone(&editor_arc);
        app.on_block_cancelled(move |_id| {
            if let Ok(mut ed) = editor_arc.lock() {
                ed.cancel_editing_block();
                let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                if let Some(w) = app_weak.upgrade() {
                    w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                }
            }
        });
    }

    // Callback: Pressionar Enter no bloco (cria novo bloco abaixo e foca)
    {
        let app_weak = app_weak.clone();
        let editor_arc = Arc::clone(&editor_arc);
        let state_arc = Arc::clone(&state_arc);
        let grimoire_arc = Arc::clone(&grimoire_arc);
        let tab_arc = Arc::clone(&tab_arc);
        let dirty_since = Arc::clone(&dirty_since);

        app.on_block_enter_pressed(move |id, current_text| {
            let mut changed = false;
            if let Ok(mut ed) = editor_arc.lock() {
                ed.split_or_insert_block_below(id as usize, current_text.as_str());
                let updated_content = ed.content();
                changed = true;

                if let Ok(mut st) = state_arc.lock() {
                    st.active_note_content = updated_content.clone();
                }

                let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                if let Some(w) = app_weak.upgrade() {
                    w.set_active_note_content(updated_content.as_str().into());
                    w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                }
            }
            if changed {
                save_active_note_to_disk(&app_weak, &grimoire_arc, &editor_arc, &tab_arc, &dirty_since);
            }
        });
    }

    // Callback: Pressionar Backspace / Unir em bloco vazio
    {
        let app_weak = app_weak.clone();
        let editor_arc = Arc::clone(&editor_arc);
        let state_arc = Arc::clone(&state_arc);
        let grimoire_arc = Arc::clone(&grimoire_arc);
        let tab_arc = Arc::clone(&tab_arc);
        let dirty_since = Arc::clone(&dirty_since);

        app.on_block_backspace_pressed(move |id| {
            let mut changed = false;
            if let Ok(mut ed) = editor_arc.lock() {
                ed.delete_empty_block_and_merge_previous(id as usize);
                let updated_content = ed.content();
                changed = true;

                if let Ok(mut st) = state_arc.lock() {
                    st.active_note_content = updated_content.clone();
                }

                let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                if let Some(w) = app_weak.upgrade() {
                    w.set_active_note_content(updated_content.as_str().into());
                    w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                }
            }
            if changed {
                save_active_note_to_disk(&app_weak, &grimoire_arc, &editor_arc, &tab_arc, &dirty_since);
            }
        });
    }

    // Callback: Navegação para bloco anterior (↑)
    {
        let app_weak = app_weak.clone();
        let editor_arc = Arc::clone(&editor_arc);
        let state_arc = Arc::clone(&state_arc);

        app.on_block_navigate_up(move |_id, current_text| {
            if let Ok(mut ed) = editor_arc.lock() {
                ed.navigate_to_previous_block_with_save(Some(current_text.as_str()));
                let updated_content = ed.content();

                if let Ok(mut st) = state_arc.lock() {
                    st.active_note_content = updated_content.clone();
                }

                let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                if let Some(w) = app_weak.upgrade() {
                    w.set_active_note_content(updated_content.as_str().into());
                    w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                }
            }
        });
    }

    // Callback: Navegação para próximo bloco (↓)
    {
        let app_weak = app_weak.clone();
        let editor_arc = Arc::clone(&editor_arc);
        let state_arc = Arc::clone(&state_arc);

        app.on_block_navigate_down(move |_id, current_text| {
            if let Ok(mut ed) = editor_arc.lock() {
                ed.navigate_to_next_block_with_save(Some(current_text.as_str()));
                let updated_content = ed.content();

                if let Ok(mut st) = state_arc.lock() {
                    st.active_note_content = updated_content.clone();
                }

                let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                if let Some(w) = app_weak.upgrade() {
                    w.set_active_note_content(updated_content.as_str().into());
                    w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                }
            }
        });
    }

    // Callback: Adicionar novo bloco no final da nota
    {
        let app_weak = app_weak.clone();
        let editor_arc = Arc::clone(&editor_arc);
        let state_arc = Arc::clone(&state_arc);

        app.on_add_block_at_end_requested(move || {
            if let Ok(mut ed) = editor_arc.lock() {
                let blocks = ed.generate_render_blocks();
                if let Some(last_block) = blocks.last() {
                    let last_id = last_block.id;
                    let last_raw = last_block.raw_text.clone();
                    ed.split_or_insert_block_below(last_id, &last_raw);
                } else {
                    ed.set_content("Novo parágrafo");
                    ed.start_editing_block(0);
                }
                let updated_content = ed.content();

                if let Ok(mut st) = state_arc.lock() {
                    st.active_note_content = updated_content.clone();
                }

                let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                if let Some(w) = app_weak.upgrade() {
                    w.set_active_note_content(updated_content.as_str().into());
                    w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                }
            }
        });
    }

    // Callback: Alternar barra lateral
    {
        let app_weak = app_weak.clone();
        let state_arc = Arc::clone(&state_arc);
        app.on_toggle_sidebar(move || {
            if let Ok(mut st) = state_arc.lock() {
                let collapsed = st.toggle_sidebar();
                if let Some(w) = app_weak.upgrade() {
                    w.set_sidebar_collapsed(collapsed);
                }
            }
        });
    }

    // Callback: Alternar pasta na árvore
    {
        let app_weak = app_weak.clone();
        let state_arc = Arc::clone(&state_arc);
        app.on_folder_toggled(move |folder_path| {
            if let Ok(mut st) = state_arc.lock() {
                st.toggle_folder(folder_path.as_str());
                let items = to_slint_tree(&st.visible_tree_items());
                if let Some(w) = app_weak.upgrade() {
                    w.set_file_tree(ModelRc::new(VecModel::from(items)));
                }
            }
        });
    }

    // Callback: Criar Pasta ou Subpasta na barra lateral
    {
        let app_weak = app_weak.clone();
        let state_arc = Arc::clone(&state_arc);
        let grimoire_arc = Arc::clone(&grimoire_arc);
        app.on_new_folder_requested(move |parent_folder, folder_name| {
            let parent_str = parent_folder.as_str().trim();
            let name_str = folder_name.as_str().trim();
            let parent_opt = if parent_str.is_empty() {
                None
            } else {
                Some(parent_str)
            };

            let created_rel = if let Ok(mut st) = state_arc.lock() {
                match st.create_folder(parent_opt, name_str) {
                    Ok(rel_path) => {
                        let items = to_slint_tree(&st.visible_tree_items());
                        if let Some(w) = app_weak.upgrade() {
                            w.set_file_tree(ModelRc::new(VecModel::from(items)));
                        }
                        Some(rel_path)
                    }
                    Err(err) => {
                        tracing::warn!("Falha ao criar pasta na árvore: {}", err);
                        None
                    }
                }
            } else {
                None
            };

            if let Some(rel_path) = created_rel {
                if let Ok(gm) = grimoire_arc.lock() {
                    if gm.active_grimoire().is_some() {
                        if let Err(err) = gm.create_folder_in_active(&rel_path) {
                            tracing::warn!("Falha ao criar pasta no disco: {}", err);
                        }
                    }
                }
            }
        });
    }

    // Callback: Mover arquivo ou pasta por Drag & Drop na barra lateral
    {
        let app_weak = app_weak.clone();
        let state_arc = Arc::clone(&state_arc);
        let grimoire_arc = Arc::clone(&grimoire_arc);
        let tab_arc = Arc::clone(&tab_arc);
        app.on_item_moved(move |source_path, target_folder| {
            let src = source_path.as_str().trim();
            let dst = target_folder.as_str().trim();
            let dst_opt = if dst.is_empty() { None } else { Some(dst) };

            // Primeiro move no disco caso haja Grimório ativo (e arquivo exista no disco)
            if let Ok(gm) = grimoire_arc.lock() {
                if let Some(active) = gm.active_grimoire() {
                    if active.path.join(src).exists() {
                        if let Err(err) = gm.move_entry_in_active(src, dst) {
                            tracing::warn!("Falha ao mover item no disco: {}", err);
                            return;
                        }
                    }
                }
            }

            // Atualiza árvore de estado em memória
            let moved_info = if let Ok(mut st) = state_arc.lock() {
                match st.move_entry(src, dst_opt) {
                    Ok((new_path, is_folder)) => {
                        let items = to_slint_tree(&st.visible_tree_items());
                        if let Some(w) = app_weak.upgrade() {
                            w.set_file_tree(ModelRc::new(VecModel::from(items)));
                        }
                        Some((new_path, is_folder))
                    }
                    Err(err) => {
                        tracing::warn!("Falha ao mover item na árvore: {}", err);
                        None
                    }
                }
            } else {
                None
            };

            // Atualiza abas abertas para refletir o novo caminho
            if let Some((new_path, is_folder)) = moved_info {
                if let Ok(mut tm) = tab_arc.lock() {
                    tm.update_paths_on_move(src, &new_path, is_folder);
                    if let Some(w) = app_weak.upgrade() {
                        let tabs = to_slint_tabs(tm.active_pane());
                        w.set_tabs(ModelRc::new(VecModel::from(tabs)));
                    }
                }
            }
        });
    }

    // Callback: Selecionar nota/membrana/grafo na barra lateral (leitura real do disco)
    {
        let app_weak = app_weak.clone();
        let state_arc = Arc::clone(&state_arc);
        let tab_arc = Arc::clone(&tab_arc);
        let editor_arc = Arc::clone(&editor_arc);
        let canvas_arc = Arc::clone(&canvas_arc);
        let graph_arc = Arc::clone(&graph_arc);
        let grimoire_arc = Arc::clone(&grimoire_arc);
        let dirty_since = Arc::clone(&dirty_since);
        let active_grafo_rel = Arc::clone(&active_grafo_rel);
        let doc_editor_arc = Arc::clone(&doc_editor_arc);
        let theme_arc = Arc::clone(&theme_arc);
        app.on_note_selected(move |note_path| {
            open_vault_document(
                note_path.as_str(),
                &app_weak,
                &state_arc,
                &tab_arc,
                &editor_arc,
                &canvas_arc,
                &graph_arc,
                &grimoire_arc,
                &dirty_since,
                &active_grafo_rel,
            );
            if let Ok(ed) = editor_arc.lock() {
                if let Ok(mut doc) = doc_editor_arc.lock() {
                    doc.set_text(&ed.content());
                }
            }
            render_doc_surface(&app_weak, &doc_editor_arc, &theme_arc);
        });
    }

    // Callback: Selecionar aba no topo (leitura real do disco)
    {
        let app_weak = app_weak.clone();
        let state_arc = Arc::clone(&state_arc);
        let tab_arc = Arc::clone(&tab_arc);
        let editor_arc = Arc::clone(&editor_arc);
        let canvas_arc = Arc::clone(&canvas_arc);
        let graph_arc = Arc::clone(&graph_arc);
        let grimoire_arc = Arc::clone(&grimoire_arc);
        let dirty_since = Arc::clone(&dirty_since);
        let active_grafo_rel = Arc::clone(&active_grafo_rel);
        let doc_editor_arc = Arc::clone(&doc_editor_arc);
        let theme_arc = Arc::clone(&theme_arc);
        app.on_tab_selected(move |idx| {
            let selected_path = if let Ok(mut tm) = tab_arc.lock() {
                if tm.active_pane_mut().select_tab(idx as usize) {
                    tm.active_pane().active_tab().map(|t| t.path.clone())
                } else {
                    None
                }
            } else {
                None
            };

            if let Some(path) = selected_path {
                open_vault_document(
                    &path,
                    &app_weak,
                    &state_arc,
                    &tab_arc,
                    &editor_arc,
                    &canvas_arc,
                    &graph_arc,
                    &grimoire_arc,
                    &dirty_since,
                    &active_grafo_rel,
                );
                if let Ok(ed) = editor_arc.lock() {
                    if let Ok(mut doc) = doc_editor_arc.lock() {
                        doc.set_text(&ed.content());
                    }
                }
                render_doc_surface(&app_weak, &doc_editor_arc, &theme_arc);
            }
        });
    }

    // Callback: Fechar aba
    {
        let app_weak = app_weak.clone();
        let tab_arc = Arc::clone(&tab_arc);
        let canvas_arc = Arc::clone(&canvas_arc);
        let grimoire_arc = Arc::clone(&grimoire_arc);
        app.on_tab_closed(move |idx| {
            if let Ok(mut tm) = tab_arc.lock() {
                let _ = tm.active_pane_mut().close_tab(idx as usize);

                if let Some(w) = app_weak.upgrade() {
                    let tabs = to_slint_tabs(tm.active_pane());
                    w.set_tabs(ModelRc::new(VecModel::from(tabs)));

                    if let Some(active_tab) = tm.active_pane().active_tab() {
                        let title = active_tab.title.clone();
                        let is_membrane = active_tab.is_membrane();
                        let icon_str = active_tab.icon.clone().unwrap_or_default();
                        let content = format!("# {}\n\nConteúdo da nota ativa.", title);
                        w.set_is_canvas_view(is_membrane);
                        w.set_active_note_title(title.as_str().into());
                        w.set_active_note_icon(icon_str.as_str().into());
                        w.set_active_note_content(content.as_str().into());

                        if is_membrane {
                            if let Ok(gm) = grimoire_arc.lock() {
                                if let Some(active) = gm.active_grimoire() {
                                    let full_path = active.path.join(&active_tab.path);
                                    if let Ok(mut cc) = canvas_arc.lock() {
                                        if let Err(e) = cc.load_from_file(&full_path) {
                                            tracing::warn!("Falha ao carregar membrana {}: {}", full_path.display(), e);
                                        }
                                    }
                                }
                            }

                            if let Ok(cc) = canvas_arc.lock() {
                                let (nodes, edges) = cc.to_visual_models();
                                w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                                w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                                w.set_canvas_zoom_level(cc.zoom);
                                w.set_canvas_node_count(cc.canvas_data.node_count() as i32);
                                w.set_canvas_edge_count(cc.canvas_data.edge_count() as i32);
                            }
                        }
                    } else {
                        w.set_is_canvas_view(false);
                        w.set_active_note_title("Sem abas abertas".into());
                        w.set_active_note_icon("".into());
                        w.set_active_note_content("Abra uma nota na barra lateral ou pressione Ctrl+O para buscar.".into());
                    }
                }
            }
        });
    }

    // Callback: Voltar no histórico (Alt+Left)
    {
        let app_weak = app_weak.clone();
        let tab_arc = Arc::clone(&tab_arc);
        let editor_arc = Arc::clone(&editor_arc);
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_go_back(move || {
            if let Ok(mut tm) = tab_arc.lock() {
                if let Some(path) = tm.navigate_back() {
                    let is_membrane = gnosis_core::path::DocumentKind::from_path_str(&path).is_membrane();
                    let title = gnosis_app::tabs::clean_title_from_path(&path);
                    let content = format!("# {}\n\nNavegação retornada para `{}`.", title, path);

                    if let Ok(mut ed) = editor_arc.lock() {
                        ed.set_content(&content);
                    }

                    if let Some(w) = app_weak.upgrade() {
                        w.set_is_graph_view(false);
                        w.set_is_canvas_view(is_membrane);
                        w.set_active_note_title(title.into());
                        w.set_active_note_content(content.as_str().into());
                        w.set_can_go_back(tm.history.can_go_back());
                        w.set_can_go_forward(tm.history.can_go_forward());

                        let tabs = to_slint_tabs(tm.active_pane());
                        w.set_tabs(ModelRc::new(VecModel::from(tabs)));

                        if is_membrane {
                            if let Ok(cc) = canvas_arc.lock() {
                                let (nodes, edges) = cc.to_visual_models();
                                w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                                w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                                w.set_canvas_zoom_level(cc.zoom);
                                w.set_canvas_node_count(cc.canvas_data.node_count() as i32);
                                w.set_canvas_edge_count(cc.canvas_data.edge_count() as i32);
                            }
                        } else if let Ok(ed) = editor_arc.lock() {
                            let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                            w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                        }
                    }
                }
            }
        });
    }

    // Callback: Avançar no histórico (Alt+Right)
    {
        let app_weak = app_weak.clone();
        let tab_arc = Arc::clone(&tab_arc);
        let editor_arc = Arc::clone(&editor_arc);
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_go_forward(move || {
            if let Ok(mut tm) = tab_arc.lock() {
                if let Some(path) = tm.navigate_forward() {
                    let is_membrane = gnosis_core::path::DocumentKind::from_path_str(&path).is_membrane();
                    let title = gnosis_app::tabs::clean_title_from_path(&path);
                    let content = format!("# {}\n\nNavegação avançada para `{}`.", title, path);

                    if let Ok(mut ed) = editor_arc.lock() {
                        ed.set_content(&content);
                    }

                    if let Some(w) = app_weak.upgrade() {
                        w.set_is_graph_view(false);
                        w.set_is_canvas_view(is_membrane);
                        w.set_active_note_title(title.into());
                        w.set_active_note_content(content.as_str().into());
                        w.set_can_go_back(tm.history.can_go_back());
                        w.set_can_go_forward(tm.history.can_go_forward());

                        let tabs = to_slint_tabs(tm.active_pane());
                        w.set_tabs(ModelRc::new(VecModel::from(tabs)));

                        if is_membrane {
                            if let Ok(cc) = canvas_arc.lock() {
                                let (nodes, edges) = cc.to_visual_models();
                                w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                                w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                                w.set_canvas_zoom_level(cc.zoom);
                                w.set_canvas_node_count(cc.canvas_data.node_count() as i32);
                                w.set_canvas_edge_count(cc.canvas_data.edge_count() as i32);
                            }
                        } else if let Ok(ed) = editor_arc.lock() {
                            let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                            w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                        }
                    }
                }
            }
        });
    }

    // Callback: Alternar Split View
    {
        let app_weak = app_weak.clone();
        let tab_arc = Arc::clone(&tab_arc);
        app.on_toggle_split(move || {
            if let Ok(mut tm) = tab_arc.lock() {
                let new_split = if tm.split_direction == SplitDirection::Single {
                    SplitDirection::Horizontal
                } else {
                    SplitDirection::Single
                };

                tm.set_split(new_split);
                let is_split = new_split != SplitDirection::Single;

                if let Some(w) = app_weak.upgrade() {
                    w.set_is_split(is_split);
                    if is_split {
                        w.set_secondary_note_title("Nota em Split View".into());
                        w.set_secondary_note_content(
                            "Visualização dividida lado a lado ativada para produtividade máxima.".into(),
                        );
                    }
                }
            }
        });
    }

    // Callback: Abrir Quick Switcher (Ctrl+O) ou Paleta de Comandos (Ctrl+P)
    {
        let app_weak = app_weak.clone();
        let quick_arc = Arc::clone(&quick_arc);
        app.on_open_quick_switcher(move |mode_str| {
            let mode = if mode_str.as_str() == "commands" {
                QuickMode::Commands
            } else {
                QuickMode::Files
            };

            let placeholder = match mode {
                QuickMode::Files => "Digite para buscar uma nota no Vault (Ctrl+O)...",
                QuickMode::Commands => "Digite um comando para executar (Ctrl+P)...",
            };

            if let Ok(mut qm) = quick_arc.lock() {
                qm.open(mode);
                let slint_items = to_slint_quick_items(&qm.filtered_items, qm.selected_index);

                if let Some(w) = app_weak.upgrade() {
                    w.set_quick_switcher_placeholder(placeholder.into());
                    w.set_quick_items(ModelRc::new(VecModel::from(slint_items)));
                    w.set_quick_selected_index(qm.selected_index as i32);
                    w.set_quick_switcher_open(true);
                }
            }
        });
    }

    // Callback: Atualização do texto de busca no Quick Switcher
    {
        let app_weak = app_weak.clone();
        let quick_arc = Arc::clone(&quick_arc);
        app.on_quick_query_changed(move |query| {
            if let Ok(mut qm) = quick_arc.lock() {
                qm.set_query(query.as_str());
                let slint_items = to_slint_quick_items(&qm.filtered_items, qm.selected_index);

                if let Some(w) = app_weak.upgrade() {
                    w.set_quick_items(ModelRc::new(VecModel::from(slint_items)));
                    w.set_quick_selected_index(qm.selected_index as i32);
                }
            }
        });
    }

    // Callback: Seleção de item no Quick Switcher
    {
        let app_weak = app_weak.clone();
        let quick_arc = Arc::clone(&quick_arc);
        let tab_arc = Arc::clone(&tab_arc);
        let state_arc = Arc::clone(&state_arc);
        let editor_arc = Arc::clone(&editor_arc);
        let graph_arc = Arc::clone(&graph_arc);
        let canvas_arc = Arc::clone(&canvas_arc);
        let theme_arc = Arc::clone(&theme_arc);
        let grimoire_arc = Arc::clone(&grimoire_arc);
        let dirty_since = Arc::clone(&dirty_since);
        let active_grafo_rel = Arc::clone(&active_grafo_rel);

        app.on_quick_item_clicked(move |idx| {
            let mut action_opt = None;

            if let Ok(qm) = quick_arc.lock() {
                if let Some(item) = qm.filtered_items.get(idx as usize) {
                    action_opt = Some((item.item_type, item.action_id.clone(), item.title.clone()));
                }
            }

            if let Some((item_type, action_id, _title)) = action_opt {
                match item_type {
                    gnosis_app::QuickItemType::Note => {
                        open_vault_document(
                            &action_id,
                            &app_weak,
                            &state_arc,
                            &tab_arc,
                            &editor_arc,
                            &canvas_arc,
                            &graph_arc,
                            &grimoire_arc,
                            &dirty_since,
                            &active_grafo_rel,
                        );
                    }
                    gnosis_app::QuickItemType::Command => {
                        info!("Executando comando da paleta: {}", action_id);
                        if action_id == "cmd_graph" {
                            if let Some(w) = app_weak.upgrade() {
                                w.set_is_graph_view(true);
                                w.set_is_canvas_view(false);
                                if let Ok(mut gc) = graph_arc.lock() {
                                    gc.wake_up();
                                    let nodes = to_slint_graph_nodes(&gc.get_visual_nodes(400.0, 300.0));
                                    let edges = to_slint_graph_edges(&gc.get_visual_edges(400.0, 300.0));
                                    w.set_graph_nodes(ModelRc::new(VecModel::from(nodes)));
                                    w.set_graph_edges(ModelRc::new(VecModel::from(edges)));
                                }
                            }
                        } else if action_id == "cmd_canvas" {
                            if let Some(w) = app_weak.upgrade() {
                                w.set_is_canvas_view(true);
                                w.set_is_graph_view(false);
                                if let Ok(cc) = canvas_arc.lock() {
                                    let (nodes, edges) = cc.to_visual_models();
                                    w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                                    w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                                    w.set_canvas_zoom_level(cc.zoom);
                                    w.set_canvas_node_count(cc.canvas_data.node_count() as i32);
                                    w.set_canvas_edge_count(cc.canvas_data.edge_count() as i32);
                                }
                            }
                        } else if action_id == "cmd_toggle_sidebar" {
                            if let Ok(mut st) = state_arc.lock() {
                                let col = st.toggle_sidebar();
                                if let Some(w) = app_weak.upgrade() {
                                    w.set_sidebar_collapsed(col);
                                }
                            }
                        } else if action_id == "cmd_toggle_theme" {
                            if let Ok(mut tm) = theme_arc.lock() {
                                let next = tm.cycle_next().clone();
                                if let Some(w) = app_weak.upgrade() {
                                    apply_theme_to_slint(&w, &next);
                                }
                            }
                        } else if action_id == "cmd_sync_now" {
                            if let Some(w) = app_weak.upgrade() {
                                w.set_sync_modal_open(true);
                            }
                        } else if action_id == "cmd_pick_sticker" {
                            if let Some(w) = app_weak.upgrade() {
                                w.set_sticker_picker_open(true);
                            }
                        }

                    }
                    _ => {}
                }
            }

            if let Ok(mut qm) = quick_arc.lock() {
                qm.close();
            }
            if let Some(w) = app_weak.upgrade() {
                w.set_quick_switcher_open(false);
            }
        });
    }

    // Callback: Fechar Quick Switcher (Esc ou clique fora)
    {
        let app_weak = app_weak.clone();
        let quick_arc = Arc::clone(&quick_arc);
        app.on_quick_close_requested(move || {
            if let Ok(mut qm) = quick_arc.lock() {
                qm.close();
            }
            if let Some(w) = app_weak.upgrade() {
                w.set_quick_switcher_open(false);
            }
        });
    }

    // Callback: Abrir Diálogo de Sincronização P2P (via clique na StatusBar ou comando)
    {
        let app_weak = app_weak.clone();
        app.on_open_sync_modal(move || {
            if let Some(w) = app_weak.upgrade() {
                w.set_sync_modal_open(true);
            }
        });
    }

    // Callback: Gerar Código de Pareamento P2P (GNO-XXXX-XXXX)
    {
        let app_weak = app_weak.clone();
        let sync_arc = Arc::clone(&sync_arc);
        app.on_sync_generate_code(move || {
            if let Ok(mut sc) = sync_arc.lock() {
                let code = sc.generate_code();
                let qr_img = sc.create_qr_image();
                if let Some(w) = app_weak.upgrade() {
                    w.set_sync_modal_room_code(code.as_str().into());
                    if let Some(img) = qr_img {
                        w.set_sync_modal_qr_image(img);
                        w.set_sync_modal_has_qr(true);
                    }
                    w.set_sync_modal_status("Novo código e QR Code gerados. Aponte a câmera mobile ou compartilhe o código.".into());
                }
            }
        });
    }

    // Callback: Entrar em Sala P2P via Código de Pareamento
    {
        let app_weak = app_weak.clone();
        let sync_arc = Arc::clone(&sync_arc);
        app.on_sync_join_room(move |code| {
            if let Ok(mut sc) = sync_arc.lock() {
                match sc.join_room(code.as_str(), "Você") {
                    Ok(room_code) => {
                        let peers = to_slint_peers(&sc.peers);
                        let qr_img = sc.create_qr_image();
                        if let Some(w) = app_weak.upgrade() {
                            w.set_sync_modal_connected(true);
                            w.set_sync_modal_room_code(room_code.as_str().into());
                            if let Some(img) = qr_img {
                                w.set_sync_modal_qr_image(img);
                                w.set_sync_modal_has_qr(true);
                            }
                            w.set_sync_modal_status(format!("Conectado à sala {} com criptografia ChaCha20-Poly1305 E2EE.", room_code).into());
                            w.set_sync_modal_peers(ModelRc::new(VecModel::from(peers)));
                            w.set_sync_status(format!("P2P Conectado ({})", room_code).into());
                            w.set_sync_color(parse_color("#10b981"));
                        }
                    }
                    Err(err) => {
                        if let Some(w) = app_weak.upgrade() {
                            w.set_sync_modal_status(format!("Falha na conexão: {}", err).into());
                        }
                    }
                }
            }
        });
    }

    // Callback: Desconectar da Sala P2P
    {
        let app_weak = app_weak.clone();
        let sync_arc = Arc::clone(&sync_arc);
        app.on_sync_leave_room(move || {
            if let Ok(mut sc) = sync_arc.lock() {
                sc.leave_room();
                let peers = to_slint_peers(&sc.peers);
                if let Some(w) = app_weak.upgrade() {
                    w.set_sync_modal_connected(false);
                    w.set_sync_modal_has_qr(false);
                    w.set_sync_modal_status("Desconectado da sala P2P. Modo local ativo.".into());
                    w.set_sync_modal_peers(ModelRc::new(VecModel::from(peers)));
                    w.set_sync_status("Sincronizado (Local)".into());
                    w.set_sync_color(parse_color("#10b981"));
                }
            }
        });
    }

    // Callback: Fechar Diálogo de Sincronização P2P
    {
        let app_weak = app_weak.clone();
        app.on_sync_close_modal(move || {
            if let Some(w) = app_weak.upgrade() {
                w.set_sync_modal_open(false);
            }
        });
    }

    // Callbacks do Seletor Modal de Emojis e Stickers (StickerPicker)
    // 1. Abrir o Seletor
    {
        let app_weak = app_weak.clone();
        let sticker_arc = Arc::clone(&sticker_arc);
        app.on_open_sticker_picker(move || {
            if let Ok(sc) = sticker_arc.lock() {
                let items = to_slint_stickers(sc.all_items());
                if let Some(w) = app_weak.upgrade() {
                    w.set_sticker_picker_open(true);
                    w.set_sticker_picker_category("Todos".into());
                    w.set_sticker_picker_items(ModelRc::new(VecModel::from(items)));
                }
            }
        });
    }

    // 2. Busca Difusa em Tempo Real
    {
        let app_weak = app_weak.clone();
        let sticker_arc = Arc::clone(&sticker_arc);
        app.on_sticker_query_changed(move |query| {
            if let Ok(sc) = sticker_arc.lock() {
                let filtered = sc.search(query.as_str());
                let items = to_slint_stickers(&filtered);
                if let Some(w) = app_weak.upgrade() {
                    w.set_sticker_picker_items(ModelRc::new(VecModel::from(items)));
                }
            }
        });
    }

    // 3. Filtrar por Categoria
    {
        let app_weak = app_weak.clone();
        let sticker_arc = Arc::clone(&sticker_arc);
        app.on_sticker_category_selected(move |category| {
            if let Ok(sc) = sticker_arc.lock() {
                let filtered = sc.filter_by_category(category.as_str());
                let items = to_slint_stickers(&filtered);
                if let Some(w) = app_weak.upgrade() {
                    w.set_sticker_picker_category(category);
                    w.set_sticker_picker_items(ModelRc::new(VecModel::from(items)));
                }
            }
        });
    }

    // 4. Selecionar Sticker / Emoji para a Nota Ativa
    {
        let app_weak = app_weak.clone();
        let state_arc = Arc::clone(&state_arc);
        let tab_arc = Arc::clone(&tab_arc);
        let editor_arc = Arc::clone(&editor_arc);
        app.on_sticker_selected(move |icon| {
            let icon_str = icon.as_str();

            if let Ok(mut st) = state_arc.lock() {
                st.active_note_icon = icon_str.to_string();
                if let Some(ref p) = st.active_note_path.clone() {
                    st.set_entry_icon(p, Some(icon_str.to_string()));
                }
            }

            if let Ok(mut ed) = editor_arc.lock() {
                let current_content = ed.content();
                let updated = gnosis_markdown::update_frontmatter_stickers(
                    &current_content,
                    Some(icon_str),
                    None,
                    None,
                );
                ed.set_content(&updated);
            }

            if let Ok(mut tm) = tab_arc.lock() {
                if let Some(tab) = tm.active_pane_mut().active_tab_mut() {
                    tab.icon = Some(icon_str.to_string());
                }
            }

            if let Some(w) = app_weak.upgrade() {
                w.set_active_note_icon(icon.clone());
                w.set_sticker_picker_open(false);

                if let Ok(tm) = tab_arc.lock() {
                    let tabs = to_slint_tabs(tm.active_pane());
                    w.set_tabs(ModelRc::new(VecModel::from(tabs)));
                }

                if let Ok(st) = state_arc.lock() {
                    let items = to_slint_tree(&st.visible_tree_items());
                    w.set_file_tree(ModelRc::new(VecModel::from(items)));
                }

                if let Ok(ed) = editor_arc.lock() {
                    let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                    w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                }
            }

            info!("Sticker '{}' aplicado à nota ativa com sucesso.", icon_str);
        });
    }

    // 5. Fechar o Seletor
    {
        let app_weak = app_weak.clone();
        app.on_sticker_close_requested(move || {
            if let Some(w) = app_weak.upgrade() {
                w.set_sticker_picker_open(false);
            }
        });
    }

    // Callbacks do Modal de Configurações (Settings)
    // 1. Abrir Modal de Configurações
    {
        let app_weak = app_weak.clone();
        let settings_arc = Arc::clone(&settings_arc);
        app.on_open_settings(move || {
            if let Ok(mut sc) = settings_arc.lock() {
                sc.open();
                let tab_idx = sc.active_tab_index();
                if let Some(w) = app_weak.upgrade() {
                    w.set_settings_open(true);
                    w.set_settings_active_tab(tab_idx);
                }
                info!("Modal de Configurações aberto na aba {}.", tab_idx);
            }
        });
    }

    // 2. Fechar Modal de Configurações
    {
        let app_weak = app_weak.clone();
        let settings_arc = Arc::clone(&settings_arc);
        app.on_close_settings(move || {
            if let Ok(mut sc) = settings_arc.lock() {
                sc.close();
                if let Some(w) = app_weak.upgrade() {
                    w.set_settings_open(false);
                }
                info!("Modal de Configurações fechado.");
            }
        });
    }

    // 3. Selecionar Aba
    {
        let app_weak = app_weak.clone();
        let settings_arc = Arc::clone(&settings_arc);
        app.on_settings_tab_selected(move |tab_idx| {
            if let Ok(mut sc) = settings_arc.lock() {
                sc.select_tab_by_index(tab_idx);
                let actual = sc.active_tab_index();
                if let Some(w) = app_weak.upgrade() {
                    w.set_settings_active_tab(actual);
                }
            }
        });
    }

    // 4. Alterar Tamanho da Fonte
    {
        let app_weak = app_weak.clone();
        let settings_arc = Arc::clone(&settings_arc);
        app.on_settings_font_size_changed(move |new_size| {
            if let Ok(mut sc) = settings_arc.lock() {
                sc.settings_mut().set_font_size(new_size as u32);
                let actual = sc.settings().font_size as i32;
                if let Some(w) = app_weak.upgrade() {
                    w.set_settings_font_size(actual);
                }
            }
        });
    }

    // 5. Alterar Tamanho da Tabulação
    {
        let app_weak = app_weak.clone();
        let settings_arc = Arc::clone(&settings_arc);
        app.on_settings_tab_size_changed(move |new_tab| {
            if let Ok(mut sc) = settings_arc.lock() {
                sc.settings_mut().set_tab_size(new_tab as u32);
                let actual = sc.settings().tab_size as i32;
                if let Some(w) = app_weak.upgrade() {
                    w.set_settings_tab_size(actual);
                }
            }
        });
    }

    // 6. Alternar Quebra de Linha
    {
        let app_weak = app_weak.clone();
        let settings_arc = Arc::clone(&settings_arc);
        app.on_settings_line_wrapping_toggled(move || {
            if let Ok(mut sc) = settings_arc.lock() {
                let current = sc.settings().line_wrapping;
                sc.settings_mut().line_wrapping = !current;
                let actual = sc.settings().line_wrapping;
                if let Some(w) = app_weak.upgrade() {
                    w.set_settings_line_wrapping(actual);
                }
            }
        });
    }

    // 7. Alternar Editor Padrão Live Preview
    {
        let app_weak = app_weak.clone();
        let settings_arc = Arc::clone(&settings_arc);
        app.on_settings_default_live_preview_toggled(move || {
            if let Ok(mut sc) = settings_arc.lock() {
                let current = sc.settings().default_live_preview;
                sc.settings_mut().default_live_preview = !current;
                let actual = sc.settings().default_live_preview;
                if let Some(w) = app_weak.upgrade() {
                    w.set_settings_default_live_preview(actual);
                }
            }
        });
    }

    // 8. Alternar Modo Compacto
    {
        let app_weak = app_weak.clone();
        let settings_arc = Arc::clone(&settings_arc);
        app.on_settings_compact_mode_toggled(move || {
            if let Ok(mut sc) = settings_arc.lock() {
                let current = sc.settings().compact_mode;
                sc.settings_mut().compact_mode = !current;
                let actual = sc.settings().compact_mode;
                if let Some(w) = app_weak.upgrade() {
                    w.set_settings_compact_mode(actual);
                }
            }
        });
    }

    // 9. Alternar Motor Gráfico (Auto -> Software -> GPU)
    {
        let app_weak = app_weak.clone();
        let settings_arc = Arc::clone(&settings_arc);
        app.on_settings_renderer_mode_cycled(move || {
            if let Ok(mut sc) = settings_arc.lock() {
                let current = RenderBackendMode::from_str_lossy(&sc.settings().renderer_mode);
                let next = current.cycle_next();
                sc.settings_mut().renderer_mode = next.as_str().to_string();
                let _ = runtime::save_renderer_preference(next);
                info!("Preferência de motor gráfico alterada para: {}", next.display_label());
                if let Some(w) = app_weak.upgrade() {
                    w.set_settings_renderer_mode(next.display_label().into());
                }
            }
        });
    }

    // 10. Alternar Confirmação Antes de Excluir
    {
        let app_weak = app_weak.clone();
        let settings_arc = Arc::clone(&settings_arc);
        app.on_settings_confirm_before_delete_toggled(move || {
            if let Ok(mut sc) = settings_arc.lock() {
                let next = !sc.settings().confirm_before_delete;
                sc.settings_mut().confirm_before_delete = next;
                let _ = runtime::save_confirm_before_delete(next);
                if let Some(w) = app_weak.upgrade() {
                    w.set_settings_confirm_before_delete(next);
                }
            }
        });
    }

    // =========================================================================
    // MENUS DE CONTEXTO (BOTÃO DIREITO) E CONFIRMAÇÃO DE EXCLUSÃO
    // =========================================================================
    #[derive(Clone)]
    enum PendingDeleteTarget {
        SidebarEntry { path: String, is_folder: bool },
        GraphNode(String),
        CanvasSelected,
    }

    #[derive(Default)]
    struct ContextActionState {
        sidebar_path: String,
        sidebar_is_folder: bool,
        editor_block_id: Option<usize>,
        pending_delete: Option<PendingDeleteTarget>,
    }

    fn ctx_item(id: &str, label: &str, icon: &str) -> ContextMenuItem {
        ContextMenuItem {
            id: id.into(),
            label: label.into(),
            icon: icon.into(),
            is_danger: false,
            is_separator: false,
        }
    }

    fn ctx_danger(id: &str, label: &str, icon: &str) -> ContextMenuItem {
        ContextMenuItem {
            id: id.into(),
            label: label.into(),
            icon: icon.into(),
            is_danger: true,
            is_separator: false,
        }
    }

    fn ctx_sep() -> ContextMenuItem {
        ContextMenuItem {
            id: "".into(),
            label: "".into(),
            icon: "".into(),
            is_danger: false,
            is_separator: true,
        }
    }

    fn execute_delete_target(
        target: PendingDeleteTarget,
        app_weak: &slint::Weak<AppWindow>,
        state_arc: &Arc<Mutex<AppState>>,
        grimoire_arc: &Arc<Mutex<GrimoireManager>>,
        tab_arc: &Arc<Mutex<TabManager>>,
        editor_arc: &Arc<Mutex<EditorController>>,
    ) {
        match target {
            PendingDeleteTarget::SidebarEntry { path, .. } => {
                if let Ok(gm) = grimoire_arc.lock() {
                    if let Some(active) = gm.active_grimoire() {
                        if active.path.join(&path).exists() {
                            if let Err(err) = gm.delete_entry_in_active(&path) {
                                tracing::warn!("Falha ao excluir no disco: {}", err);
                                return;
                            }
                        }
                    }
                }

                let deleted_folder = if let Ok(mut st) = state_arc.lock() {
                    match st.delete_entry(&path) {
                        Ok(is_dir) => {
                            if let Some(w) = app_weak.upgrade() {
                                let items = to_slint_tree(&st.visible_tree_items());
                                w.set_file_tree(ModelRc::new(VecModel::from(items)));
                                if st.active_note_path.is_none() {
                                    w.set_active_note_title("Nenhuma nota selecionada".into());
                                    w.set_active_note_content("".into());
                                }
                            }
                            Some(is_dir)
                        }
                        Err(err) => {
                            tracing::warn!("Falha ao remover entrada da árvore: {}", err);
                            None
                        }
                    }
                } else {
                    None
                };

                if let Some(is_dir) = deleted_folder {
                    if let Ok(mut tm) = tab_arc.lock() {
                        tm.close_tabs_by_prefix(&path, is_dir);
                        if let Some(w) = app_weak.upgrade() {
                            let tabs = to_slint_tabs(tm.active_pane());
                            w.set_tabs(ModelRc::new(VecModel::from(tabs)));
                            if tm.active_pane().active_tab().is_none() {
                                if let Ok(mut ed) = editor_arc.lock() {
                                    ed.set_content("");
                                    let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                                    w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                                }
                            }
                        }
                    }
                }
            }
            PendingDeleteTarget::GraphNode(node_id) => {
                if let Some(w) = app_weak.upgrade() {
                    w.invoke_graph_delete_node_requested(node_id.as_str().into());
                }
            }
            PendingDeleteTarget::CanvasSelected => {
                if let Some(w) = app_weak.upgrade() {
                    w.invoke_canvas_delete_selected_requested();
                }
            }
        }
    }

    let ctx_state_arc = Arc::new(Mutex::new(ContextActionState::default()));

    // Fechar menu de contexto
    {
        let app_weak = app_weak.clone();
        app.on_context_menu_close_requested(move || {
            if let Some(w) = app_weak.upgrade() {
                w.set_context_menu_open(false);
            }
        });
    }

    // Botão direito em item da Sidebar
    {
        let app_weak = app_weak.clone();
        let ctx_state_arc = Arc::clone(&ctx_state_arc);
        app.on_sidebar_item_context_menu(move |path, is_folder, x, y| {
            let path_str = path.to_string();
            if let Ok(mut cs) = ctx_state_arc.lock() {
                cs.sidebar_path = path_str.clone();
                cs.sidebar_is_folder = is_folder;
            }
            let items = if is_folder {
                vec![
                    ctx_item("sb_new_note", "Nova Nota aqui", "📄"),
                    ctx_item("sb_new_folder", "Nova Subpasta", "📁"),
                    ctx_item("sb_new_membrane", "Nova Membrana aqui", "📜"),
                    ctx_sep(),
                    ctx_item("sb_copy_path", "Copiar Caminho", "📋"),
                    ctx_sep(),
                    ctx_danger("sb_delete", "Excluir Pasta", "🗑️"),
                ]
            } else {
                vec![
                    ctx_item("sb_open", "Abrir", "📖"),
                    ctx_item("sb_new_note", "Nova Nota na mesma pasta", "📄"),
                    ctx_sep(),
                    ctx_item("sb_copy_link", "Copiar [[Wikilink]]", "🔗"),
                    ctx_item("sb_copy_path", "Copiar Caminho", "📋"),
                    ctx_sep(),
                    ctx_danger("sb_delete", "Excluir Arquivo", "🗑️"),
                ]
            };
            if let Some(w) = app_weak.upgrade() {
                w.set_context_menu_items(ModelRc::new(VecModel::from(items)));
                w.set_context_menu_x(x);
                w.set_context_menu_y(y);
                w.set_context_menu_open(true);
            }
        });
    }

    // Botão direito no fundo vazio da Sidebar
    {
        let app_weak = app_weak.clone();
        let ctx_state_arc = Arc::clone(&ctx_state_arc);
        app.on_sidebar_bg_context_menu(move |x, y| {
            if let Ok(mut cs) = ctx_state_arc.lock() {
                cs.sidebar_path.clear();
                cs.sidebar_is_folder = true;
            }
            let items = vec![
                ctx_item("sb_new_note", "Nova Nota na Raiz", "📄"),
                ctx_item("sb_new_folder", "Nova Pasta na Raiz", "📁"),
                ctx_item("sb_new_membrane", "Nova Membrana na Raiz", "📜"),
            ];
            if let Some(w) = app_weak.upgrade() {
                w.set_context_menu_items(ModelRc::new(VecModel::from(items)));
                w.set_context_menu_x(x);
                w.set_context_menu_y(y);
                w.set_context_menu_open(true);
            }
        });
    }

    // Botão direito na Nota (Live Preview ou Modo Fonte)
    {
        let app_weak = app_weak.clone();
        let ctx_state_arc = Arc::clone(&ctx_state_arc);
        app.on_editor_context_menu(move |block_id, x, y| {
            let block_opt = if block_id >= 0 { Some(block_id as usize) } else { None };
            if let Ok(mut cs) = ctx_state_arc.lock() {
                cs.editor_block_id = block_opt;
            }
            let mut items = Vec::new();
            if block_opt.is_some() {
                items.push(ctx_item("ed_edit", "Editar Bloco", "✏️"));
                items.push(ctx_item("ed_copy", "Copiar Bloco", "📋"));
                items.push(ctx_item("ed_cut", "Recortar Bloco", "✂️"));
            } else {
                items.push(ctx_item("ed_copy", "Copiar Nota", "📋"));
            }
            items.push(ctx_item("ed_paste", "Colar na Nota", "📥"));
            items.push(ctx_sep());
            items.push(ctx_item("ed_ins_table", "Inserir Tabela", "📊"));
            items.push(ctx_item("ed_ins_image", "Inserir Imagem", "🖼️"));
            items.push(ctx_item("ed_ins_task", "Inserir Lista de Tarefas", "☑️"));
            items.push(ctx_item("ed_ins_code", "Inserir Bloco de Código", "💻"));
            items.push(ctx_item("ed_ins_callout", "Inserir Callout", "💡"));
            items.push(ctx_item("ed_ins_math", "Inserir Fórmula Matemática", "∑"));
            items.push(ctx_item("ed_ins_wikilink", "Inserir Wikilink", "🔗"));
            items.push(ctx_item("ed_ins_divider", "Inserir Divisor", "➖"));
            if block_opt.is_some() {
                items.push(ctx_sep());
                items.push(ctx_danger("ed_remove_block", "Remover Bloco", "🗑️"));
            }
            if let Some(w) = app_weak.upgrade() {
                w.set_context_menu_items(ModelRc::new(VecModel::from(items)));
                w.set_context_menu_x(x);
                w.set_context_menu_y(y);
                w.set_context_menu_open(true);
            }
        });
    }

    // Botão direito no Modo Grafo
    {
        let app_weak = app_weak.clone();
        app.on_graph_context_menu(move |x, y| {
            let has_sel = app_weak
                .upgrade()
                .map(|w| !w.get_graph_selected_node_id().is_empty())
                .unwrap_or(false);
            let mut items = vec![ctx_item("gr_add_node", "Novo Nó no Grafo", "➕")];
            if has_sel {
                items.push(ctx_item("gr_unpin", "Desafixar Nó Selecionado", "📌"));
                items.push(ctx_danger("gr_delete_node", "Excluir Nó Selecionado", "🗑️"));
            }
            items.push(ctx_sep());
            items.push(ctx_item("gr_reheat", "Reiniciar Física", "🔄"));
            items.push(ctx_item("gr_zoom_reset", "Resetar Zoom", "🔍"));
            items.push(ctx_item("gr_save", "Salvar Grafo", "💾"));

            if let Some(w) = app_weak.upgrade() {
                w.set_context_menu_items(ModelRc::new(VecModel::from(items)));
                w.set_context_menu_x(x);
                w.set_context_menu_y(y);
                w.set_context_menu_open(true);
            }
        });
    }

    // Botão direito no Modo Membrana / Canvas
    {
        let app_weak = app_weak.clone();
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_canvas_context_menu(move |x, y| {
            let has_sel = canvas_arc
                .lock()
                .map(|cc| cc.selected_node_id.is_some())
                .unwrap_or(false);
            let mut items = vec![
                ctx_item("cv_add_text", "Novo Card de Texto", "📝"),
                ctx_item("cv_add_note", "Vincular Nota", "📄"),
                ctx_item("cv_paste_card", "Colar como Card", "📥"),
            ];
            if has_sel {
                items.push(ctx_sep());
                items.push(ctx_item("cv_edit_card", "Editar Card Selecionado", "✏️"));
                items.push(ctx_item("cv_copy_card", "Copiar Card Selecionado", "📋"));
                items.push(ctx_danger("cv_delete_card", "Excluir Card Selecionado", "🗑️"));
            }
            items.push(ctx_sep());
            items.push(ctx_item("cv_fit_all", "Enquadrar Tudo", "🔍"));

            if let Some(w) = app_weak.upgrade() {
                w.set_context_menu_items(ModelRc::new(VecModel::from(items)));
                w.set_context_menu_x(x);
                w.set_context_menu_y(y);
                w.set_context_menu_open(true);
            }
        });
    }

    // Execução das ações selecionadas no Menu de Contexto
    {
        let app_weak = app_weak.clone();
        let ctx_state_arc = Arc::clone(&ctx_state_arc);
        let state_arc = Arc::clone(&state_arc);
        let grimoire_arc = Arc::clone(&grimoire_arc);
        let tab_arc = Arc::clone(&tab_arc);
        let editor_arc = Arc::clone(&editor_arc);
        let canvas_arc = Arc::clone(&canvas_arc);
        let settings_arc = Arc::clone(&settings_arc);
        let dirty_since = Arc::clone(&dirty_since);
        let doc_editor_arc = Arc::clone(&doc_editor_arc);
        let theme_arc = Arc::clone(&theme_arc);

        app.on_context_menu_item_selected(move |action_id| {
            if let Some(w) = app_weak.upgrade() {
                w.set_context_menu_open(false);
            }

            let (sb_path, sb_is_folder, ed_block_id) = if let Ok(cs) = ctx_state_arc.lock() {
                (cs.sidebar_path.clone(), cs.sidebar_is_folder, cs.editor_block_id)
            } else {
                (String::new(), false, None)
            };

            let target_folder = if sb_path.is_empty() {
                String::new()
            } else if sb_is_folder {
                sb_path.clone()
            } else {
                sb_path
                    .rsplit_once('/')
                    .map(|(p, _)| p.to_string())
                    .unwrap_or_default()
            };

            let request_delete = |target: PendingDeleteTarget, title: String, kind_label: &str| {
                let should_confirm = settings_arc
                    .lock()
                    .map(|sc| sc.settings().confirm_before_delete)
                    .unwrap_or(true);
                if should_confirm {
                    if let Ok(mut cs) = ctx_state_arc.lock() {
                        cs.pending_delete = Some(target);
                    }
                    if let Some(w) = app_weak.upgrade() {
                        w.set_confirm_delete_title(title.as_str().into());
                        w.set_confirm_delete_kind_label(kind_label.into());
                        w.set_confirm_delete_dont_ask_again(false);
                        w.set_confirm_delete_open(true);
                    }
                } else {
                    execute_delete_target(
                        target,
                        &app_weak,
                        &state_arc,
                        &grimoire_arc,
                        &tab_arc,
                        &editor_arc,
                    );
                }
            };

            match action_id.as_str() {
                // --- Sidebar ---
                "sb_open" => {
                    if let Some(w) = app_weak.upgrade() {
                        w.invoke_note_selected(sb_path.as_str().into());
                    }
                }
                "sb_new_folder" => {
                    if let Some(w) = app_weak.upgrade() {
                        w.set_sidebar_pending_folder_parent(target_folder.as_str().into());
                        w.set_sidebar_creating_folder(true);
                    }
                }
                "sb_new_note" => {
                    let mut base_name = "Nova Nota".to_string();
                    let mut rel_path = if target_folder.is_empty() {
                        format!("{base_name}.md")
                    } else {
                        format!("{target_folder}/{base_name}.md")
                    };
                    let default_content = "# Nova Nota\n\nComece a registrar suas ideias aqui...";
                    if let Ok(st) = state_arc.lock() {
                        let mut counter = 1;
                        while st.entries.iter().any(|e| e.path == rel_path) {
                            counter += 1;
                            base_name = format!("Nova Nota {counter}");
                            rel_path = if target_folder.is_empty() {
                                format!("{base_name}.md")
                            } else {
                                format!("{target_folder}/{base_name}.md")
                            };
                        }
                    }
                    let rel_without_ext = rel_path.trim_end_matches(".md").to_string();
                    if let Ok(gm) = grimoire_arc.lock() {
                        if gm.active_grimoire().is_some() {
                            let _ = gm.create_note_in_active(&rel_without_ext, default_content);
                        }
                    }
                    if let Ok(mut st) = state_arc.lock() {
                        let parent_opt = if target_folder.is_empty() {
                            None
                        } else {
                            st.expanded_folders.insert(target_folder.clone());
                            Some(target_folder.clone())
                        };
                        st.add_entry(gnosis_app::FileTreeEntry {
                            id: rel_path.clone(),
                            name: base_name.clone(),
                            path: rel_path.clone(),
                            is_folder: false,
                            parent_path: parent_opt,
                            icon: Some("📝".to_string()),
                        });
                        st.select_note(&rel_path, default_content);
                        if let Some(w) = app_weak.upgrade() {
                            let items = to_slint_tree(&st.visible_tree_items());
                            w.set_file_tree(ModelRc::new(VecModel::from(items)));
                            w.set_active_note_title(base_name.as_str().into());
                            w.set_active_note_icon("📝".into());
                            w.set_active_note_content(default_content.into());
                        }
                    }
                    if let Ok(mut ed) = editor_arc.lock() {
                        ed.set_content(default_content);
                        if let Some(w) = app_weak.upgrade() {
                            let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                            w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                        }
                    }
                    if let Ok(mut tm) = tab_arc.lock() {
                        tm.open_note_with_icon(&rel_path, &base_name, Some("📝".to_string()));
                        if let Some(w) = app_weak.upgrade() {
                            let tabs = to_slint_tabs(tm.active_pane());
                            w.set_tabs(ModelRc::new(VecModel::from(tabs)));
                        }
                    }
                }
                "sb_new_membrane" => {
                    let mut base_name = "Nova Membrana".to_string();
                    let mut rel_path = if target_folder.is_empty() {
                        format!("{base_name}.membrana")
                    } else {
                        format!("{target_folder}/{base_name}.membrana")
                    };
                    let default_json = r#"{"nodes":[],"edges":[]}"#;
                    if let Ok(st) = state_arc.lock() {
                        let mut counter = 1;
                        while st.entries.iter().any(|e| e.path == rel_path) {
                            counter += 1;
                            base_name = format!("Nova Membrana {counter}");
                            rel_path = if target_folder.is_empty() {
                                format!("{base_name}.membrana")
                            } else {
                                format!("{target_folder}/{base_name}.membrana")
                            };
                        }
                    }
                    if let Ok(gm) = grimoire_arc.lock() {
                        if gm.active_grimoire().is_some() {
                            let _ = gm.create_membrane_in_active(&rel_path, default_json);
                        }
                    }
                    if let Ok(mut st) = state_arc.lock() {
                        let parent_opt = if target_folder.is_empty() {
                            None
                        } else {
                            st.expanded_folders.insert(target_folder.clone());
                            Some(target_folder.clone())
                        };
                        st.add_entry(gnosis_app::FileTreeEntry {
                            id: rel_path.clone(),
                            name: base_name.clone(),
                            path: rel_path.clone(),
                            is_folder: false,
                            parent_path: parent_opt,
                            icon: Some("📜".to_string()),
                        });
                        if let Some(w) = app_weak.upgrade() {
                            let items = to_slint_tree(&st.visible_tree_items());
                            w.set_file_tree(ModelRc::new(VecModel::from(items)));
                            w.invoke_note_selected(rel_path.as_str().into());
                        }
                    }
                }
                "sb_copy_link" => {
                    let file_name = sb_path.rsplit('/').next().unwrap_or(&sb_path);
                    let clean = file_name
                        .trim_end_matches(".md")
                        .trim_end_matches(".markdown")
                        .trim_end_matches(".membrana")
                        .trim_end_matches(".canvas");
                    let _ = runtime::copy_to_clipboard(&format!("[[{clean}]]"));
                }
                "sb_copy_path" => {
                    let _ = runtime::copy_to_clipboard(&sb_path);
                }
                "sb_delete" => {
                    if !sb_path.is_empty() {
                        let kind_label = if sb_is_folder {
                            "a pasta e todo o conteúdo de"
                        } else {
                            "o arquivo"
                        };
                        request_delete(
                            PendingDeleteTarget::SidebarEntry {
                                path: sb_path.clone(),
                                is_folder: sb_is_folder,
                            },
                            sb_path,
                            kind_label,
                        );
                    }
                }

                // --- Nota / Editor ---
                "ed_edit" => {
                    if let Some(bid) = ed_block_id {
                        if let Some(w) = app_weak.upgrade() {
                            w.invoke_block_clicked(bid as i32);
                        }
                    }
                }
                "ed_copy" => {
                    if let Ok(ed) = editor_arc.lock() {
                        let text = ed_block_id
                            .and_then(|bid| ed.block_raw_text(bid))
                            .unwrap_or_else(|| ed.content());
                        let _ = runtime::copy_to_clipboard(&text);
                    }
                }
                "ed_cut" => {
                    let cut_snapshot = if let Some(bid) = ed_block_id {
                        if let Ok(mut ed) = editor_arc.lock() {
                            if let Some(text) = ed.block_raw_text(bid) {
                                let _ = runtime::copy_to_clipboard(&text);
                                ed.remove_block(bid);
                                Some((
                                    ed.content(),
                                    to_slint_ast_blocks(&ed.generate_render_blocks()),
                                    ed.word_count(),
                                    ed.char_count(),
                                ))
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some((full, ast, words, chars)) = cut_snapshot {
                        if let Ok(mut st) = state_arc.lock() {
                            st.active_note_content = full.clone();
                        }
                        if let Ok(mut tm) = tab_arc.lock() {
                            if let Some(tab) = tm.active_pane_mut().active_tab_mut() {
                                tab.is_modified = true;
                            }
                            if let Some(w) = app_weak.upgrade() {
                                w.set_tabs(ModelRc::new(VecModel::from(to_slint_tabs(tm.active_pane()))));
                            }
                        }
                        if let Some(w) = app_weak.upgrade() {
                            w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                            w.set_active_note_content(full.as_str().into());
                            w.set_word_count(words as i32);
                            w.set_char_count(chars as i32);
                        }
                        save_active_note_to_disk(&app_weak, &grimoire_arc, &editor_arc, &tab_arc, &dirty_since);
                    }
                }
                "ed_paste"
                | "ed_ins_table"
                | "ed_ins_image"
                | "ed_ins_task"
                | "ed_ins_code"
                | "ed_ins_callout"
                | "ed_ins_math"
                | "ed_ins_wikilink"
                | "ed_ins_divider"
                | "ed_remove_block" => {
                    let is_remove = action_id.as_str() == "ed_remove_block";
                    let snippet = match action_id.as_str() {
                        "ed_paste" => runtime::paste_from_clipboard().unwrap_or_default(),
                        "ed_ins_table" => "| Coluna 1 | Coluna 2 |\n| --- | --- |\n| Valor 1 | Valor 2 |".to_string(),
                        "ed_ins_image" => "![Descrição da imagem](caminho/da/imagem.png)".to_string(),
                        "ed_ins_task" => "- [ ] Nova tarefa".to_string(),
                        "ed_ins_code" => "```rust\nfn main() {\n    println!(\"Olá, Gnosis!\");\n}\n```".to_string(),
                        "ed_ins_callout" => "> [!NOTE] Observação\n> Escreva aqui o destaque.".to_string(),
                        "ed_ins_math" => "$$\nE = mc^2\n$$".to_string(),
                        "ed_ins_wikilink" => "[[Nova Nota]]".to_string(),
                        "ed_ins_divider" => "---".to_string(),
                        _ => String::new(),
                    };
                    let snapshot = if is_remove {
                        ed_block_id.and_then(|bid| {
                            editor_arc.lock().ok().and_then(|mut ed| {
                                if ed.remove_block(bid) {
                                    Some((
                                        ed.content(),
                                        to_slint_ast_blocks(&ed.generate_render_blocks()),
                                        ed.word_count(),
                                        ed.char_count(),
                                    ))
                                } else {
                                    None
                                }
                            })
                        })
                    } else if !snippet.trim().is_empty() {
                        editor_arc.lock().ok().map(|mut ed| {
                            ed.insert_markdown_snippet(ed_block_id, &snippet);
                            (
                                ed.content(),
                                to_slint_ast_blocks(&ed.generate_render_blocks()),
                                ed.word_count(),
                                ed.char_count(),
                            )
                        })
                    } else {
                        None
                    };

                    if let Some((full, ast, words, chars)) = snapshot {
                        if let Ok(mut st) = state_arc.lock() {
                            st.active_note_content = full.clone();
                        }
                        if let Ok(mut tm) = tab_arc.lock() {
                            if let Some(tab) = tm.active_pane_mut().active_tab_mut() {
                                tab.is_modified = true;
                            }
                            if let Some(w) = app_weak.upgrade() {
                                w.set_tabs(ModelRc::new(VecModel::from(to_slint_tabs(tm.active_pane()))));
                            }
                        }
                        if let Some(w) = app_weak.upgrade() {
                            w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                            w.set_active_note_content(full.as_str().into());
                            w.set_word_count(words as i32);
                            w.set_char_count(chars as i32);
                        }
                        if let Ok(mut doc) = doc_editor_arc.lock() {
                            doc.set_text(&full);
                        }
                        render_doc_surface(&app_weak, &doc_editor_arc, &theme_arc);
                        save_active_note_to_disk(&app_weak, &grimoire_arc, &editor_arc, &tab_arc, &dirty_since);
                    }
                }

                // --- Grafo ---
                "gr_add_node" => {
                    if let Some(w) = app_weak.upgrade() {
                        w.invoke_graph_add_node_requested();
                    }
                }
                "gr_unpin" => {
                    if let Some(w) = app_weak.upgrade() {
                        let node_id = w.get_graph_selected_node_id();
                        if !node_id.is_empty() {
                            w.invoke_graph_unpin_node_requested(node_id);
                        }
                    }
                }
                "gr_delete_node" => {
                    if let Some(w) = app_weak.upgrade() {
                        let node_id = w.get_graph_selected_node_id().to_string();
                        if !node_id.is_empty() {
                            request_delete(
                                PendingDeleteTarget::GraphNode(node_id.clone()),
                                node_id,
                                "o nó do grafo",
                            );
                        }
                    }
                }
                "gr_reheat" => {
                    if let Some(w) = app_weak.upgrade() {
                        w.invoke_graph_restart_physics();
                    }
                }
                "gr_zoom_reset" => {
                    if let Some(w) = app_weak.upgrade() {
                        w.invoke_graph_zoom_reset();
                    }
                }
                "gr_save" => {
                    if let Some(w) = app_weak.upgrade() {
                        w.invoke_graph_save_grafo_requested();
                    }
                }

                // --- Membrana / Canvas ---
                "cv_add_text" => {
                    if let Some(w) = app_weak.upgrade() {
                        w.invoke_canvas_add_text_requested();
                    }
                }
                "cv_add_note" => {
                    if let Some(w) = app_weak.upgrade() {
                        w.invoke_canvas_add_note_requested();
                    }
                }
                "cv_paste_card" => {
                    if let Ok(pasted) = runtime::paste_from_clipboard() {
                        if !pasted.trim().is_empty() {
                            if let Ok(mut cc) = canvas_arc.lock() {
                                let node_id = cc.add_text_card(&pasted);
                                let _ = cc.save_to_disk();
                                if let Some(w) = app_weak.upgrade() {
                                    let (nodes, edges) = cc.to_visual_models();
                                    w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                                    w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                                    w.set_canvas_node_count(cc.canvas_data.node_count() as i32);
                                    w.set_canvas_selected_node_id(node_id.as_str().into());
                                }
                            }
                        }
                    }
                }
                "cv_edit_card" => {
                    let sel = canvas_arc.lock().ok().and_then(|cc| cc.selected_node_id.clone());
                    if let (Some(node_id), Some(w)) = (sel, app_weak.upgrade()) {
                        w.invoke_canvas_node_edit_started(node_id.as_str().into());
                    }
                }
                "cv_copy_card" => {
                    if let Ok(cc) = canvas_arc.lock() {
                        if let Some(sel) = &cc.selected_node_id {
                            let (nodes, _) = cc.to_visual_models();
                            if let Some(node) = nodes.iter().find(|n| &n.id == sel) {
                                let _ = runtime::copy_to_clipboard(&node.content);
                            }
                        }
                    }
                }
                "cv_delete_card" => {
                    let sel = canvas_arc.lock().ok().and_then(|cc| cc.selected_node_id.clone());
                    if let Some(node_id) = sel {
                        request_delete(
                            PendingDeleteTarget::CanvasSelected,
                            node_id,
                            "o card da membrana",
                        );
                    }
                }
                "cv_fit_all" => {
                    if let Some(w) = app_weak.upgrade() {
                        w.invoke_canvas_fit_all();
                    }
                }
                _ => {}
            }
        });
    }

    // Cancelar modal de confirmação de exclusão
    {
        let app_weak = app_weak.clone();
        let ctx_state_arc = Arc::clone(&ctx_state_arc);
        app.on_confirm_delete_cancelled(move || {
            if let Ok(mut cs) = ctx_state_arc.lock() {
                cs.pending_delete = None;
            }
            if let Some(w) = app_weak.upgrade() {
                w.set_confirm_delete_open(false);
            }
        });
    }

    // Confirmar modal de confirmação de exclusão
    {
        let app_weak = app_weak.clone();
        let ctx_state_arc = Arc::clone(&ctx_state_arc);
        let state_arc = Arc::clone(&state_arc);
        let grimoire_arc = Arc::clone(&grimoire_arc);
        let tab_arc = Arc::clone(&tab_arc);
        let editor_arc = Arc::clone(&editor_arc);
        let settings_arc = Arc::clone(&settings_arc);

        app.on_confirm_delete_accepted(move || {
            let dont_ask = app_weak
                .upgrade()
                .map(|w| {
                    let val = w.get_confirm_delete_dont_ask_again();
                    w.set_confirm_delete_open(false);
                    val
                })
                .unwrap_or(false);

            if dont_ask {
                if let Ok(mut sc) = settings_arc.lock() {
                    sc.settings_mut().confirm_before_delete = false;
                }
                let _ = runtime::save_confirm_before_delete(false);
                if let Some(w) = app_weak.upgrade() {
                    w.set_settings_confirm_before_delete(false);
                }
            }

            let target_opt = ctx_state_arc
                .lock()
                .ok()
                .and_then(|mut cs| cs.pending_delete.take());

            if let Some(target) = target_opt {
                execute_delete_target(
                    target,
                    &app_weak,
                    &state_arc,
                    &grimoire_arc,
                    &tab_arc,
                    &editor_arc,
                );
            }
        });
    }

    // Callback: Botão Nova Nota (+) ao lado do título do Grimório
    {
        let app_weak = app_weak.clone();
        let state_arc = Arc::clone(&state_arc);
        let grimoire_arc = Arc::clone(&grimoire_arc);
        let editor_arc = Arc::clone(&editor_arc);
        let tab_arc = Arc::clone(&tab_arc);

        app.on_new_note_requested(move || {
            let mut created_title = "Nova Nota".to_string();
            let mut created_path = "Nova Nota.md".to_string();
            let default_content = "# Nova Nota\n\nComece a registrar suas ideias aqui...";

            if let Ok(gm) = grimoire_arc.lock() {
                if gm.active_grimoire().is_some() {
                    // Descobre um nome disponível
                    let existing = gm.scan_active_grimoire_relative_paths();
                    let mut counter = 1;
                    while existing.contains(&created_path) {
                        counter += 1;
                        created_title = format!("Nova Nota {}", counter);
                        created_path = format!("{}.md", created_title);
                    }

                    if let Err(e) = gm.create_note_in_active(&created_title, default_content) {
                        tracing::warn!("Falha ao criar nota no disco: {}", e);
                    }
                }
            }

            if let Ok(mut st) = state_arc.lock() {
                st.add_entry(gnosis_app::FileTreeEntry {
                    id: created_path.clone(),
                    name: created_title.clone(),
                    path: created_path.clone(),
                    is_folder: false,
                    parent_path: None,
                    icon: Some("📝".to_string()),
                });
                st.select_note(&created_path, default_content);

                if let Some(w) = app_weak.upgrade() {
                    let items = to_slint_tree(&st.visible_tree_items());
                    w.set_file_tree(ModelRc::new(VecModel::from(items)));
                    w.set_active_note_title(created_title.as_str().into());
                    w.set_active_note_icon("📝".into());
                    w.set_active_note_content(default_content.into());
                    w.set_word_count(st.word_count() as i32);
                    w.set_char_count(st.char_count() as i32);
                }
            }

            if let Ok(mut ed) = editor_arc.lock() {
                ed.set_content(default_content);
                if let Some(w) = app_weak.upgrade() {
                    let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                    w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                }
            }

            if let Ok(mut tm) = tab_arc.lock() {
                tm.open_note_with_icon(&created_path, &created_title, Some("📝".to_string()));
                if let Some(w) = app_weak.upgrade() {
                    let tabs = to_slint_tabs(tm.active_pane());
                    w.set_tabs(ModelRc::new(VecModel::from(tabs)));
                }
            }

            info!("Nova nota criada e aberta com sucesso: {}", created_path);
        });
    }

    // Callback: Botão Nova Membrana (📜) ao lado do título do Grimório
    {
        let app_weak = app_weak.clone();
        let state_arc = Arc::clone(&state_arc);
        let grimoire_arc = Arc::clone(&grimoire_arc);
        let canvas_arc = Arc::clone(&canvas_arc);
        let tab_arc = Arc::clone(&tab_arc);

        app.on_new_membrane_requested(move || {
            let mut created_title = "Nova Membrana".to_string();
            let mut created_path = "Nova Membrana.membrana".to_string();

            let mut default_data = gnosis_core::canvas::CanvasData::new();
            default_data.add_node(gnosis_core::canvas::CanvasNode::Text(gnosis_core::canvas::TextNode {
                id: "welcome_membrane".to_string(),
                x: 100,
                y: 100,
                width: 320,
                height: 180,
                color: Some("#10b981".to_string()),
                text: "### Membrana Arcana\n\nEste é o seu pergaminho infinito de pensamentos e conexões visuais.\n\n- Dê dois cliques para adicionar novos cards.\n- Arraste para reposicionar nós no espaço.".to_string(),
                extra: Default::default(),
            }));
            let default_canvas_json = serde_json::to_string_pretty(&default_data)
                .unwrap_or_else(|_| "{\"nodes\":[],\"edges\":[]}".to_string());

            let mut target_full_path = None;

            if let Ok(gm) = grimoire_arc.lock() {
                if gm.active_grimoire().is_some() {
                    let existing = gm.scan_active_grimoire_relative_paths();
                    let mut counter = 1;
                    while existing.contains(&created_path) {
                        counter += 1;
                        created_title = format!("Nova Membrana {}", counter);
                        created_path = format!("{}.membrana", created_title);
                    }

                    match gm.create_membrane_in_active(&created_title, &default_canvas_json) {
                        Ok(p) => target_full_path = Some(p),
                        Err(e) => tracing::warn!("Falha ao criar membrana no disco: {}", e),
                    }
                }
            }

            if let Ok(mut st) = state_arc.lock() {
                st.add_entry(gnosis_app::FileTreeEntry {
                    id: created_path.clone(),
                    name: created_title.clone(),
                    path: created_path.clone(),
                    is_folder: false,
                    parent_path: None,
                    icon: Some("📜".to_string()),
                });

                if let Some(w) = app_weak.upgrade() {
                    let items = to_slint_tree(&st.visible_tree_items());
                    w.set_file_tree(ModelRc::new(VecModel::from(items)));
                    w.set_active_note_title(created_title.as_str().into());
                    w.set_active_note_icon("📜".into());
                    w.set_is_graph_view(false);
                    w.set_is_canvas_view(true);
                }
            }

            if let Ok(mut tm) = tab_arc.lock() {
                tm.open_note_with_icon(&created_path, &created_title, Some("📜".to_string()));
                if let Some(w) = app_weak.upgrade() {
                    let tabs = to_slint_tabs(tm.active_pane());
                    w.set_tabs(ModelRc::new(VecModel::from(tabs)));
                }
            }

            if let Ok(mut cc) = canvas_arc.lock() {
                if let Some(full_path) = target_full_path {
                    let _ = cc.load_from_file(&full_path);
                } else {
                    let _ = cc.load_from_json(&default_canvas_json);
                }

                if let Some(w) = app_weak.upgrade() {
                    let (nodes, edges) = cc.to_visual_models();
                    w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                    w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                    w.set_canvas_zoom_level(cc.zoom);
                    w.set_canvas_node_count(cc.canvas_data.node_count() as i32);
                    w.set_canvas_edge_count(cc.canvas_data.edge_count() as i32);
                }
            }

            info!("Nova membrana criada e aberta com sucesso: {}", created_path);
        });
    }

    // Callbacks do Modal de Grimórios (Vaults)
    // 1. Abrir Modal de Grimórios
    {
        let app_weak = app_weak.clone();
        let grimoire_arc = Arc::clone(&grimoire_arc);
        app.on_open_grimoire_modal(move || {
            if let Ok(mut gm) = grimoire_arc.lock() {
                gm.open_modal();
                let grims = to_slint_grimoires(gm.known_grimoires(), gm.active_grimoire().map(|g| g.id.as_str()));
                if let Some(w) = app_weak.upgrade() {
                    w.set_grimoire_modal_open(true);
                    w.set_grimoires_list(ModelRc::new(VecModel::from(grims)));
                    w.set_grimoire_status_message("".into());
                    w.set_grimoire_status_is_error(false);
                }
                info!("Modal de Grimórios aberto.");
            }
        });
    }

    // 2. Fechar Modal de Grimórios
    {
        let app_weak = app_weak.clone();
        let grimoire_arc = Arc::clone(&grimoire_arc);
        app.on_close_grimoire_modal(move || {
            if let Ok(mut gm) = grimoire_arc.lock() {
                gm.close_modal();
                if let Some(w) = app_weak.upgrade() {
                    w.set_grimoire_modal_open(false);
                }
            }
        });
    }

    // 3. Alternar Seção do Modal
    {
        let app_weak = app_weak.clone();
        app.on_grimoire_section_changed(move |sec| {
            if let Some(w) = app_weak.upgrade() {
                w.set_grimoire_active_section(sec);
                w.set_grimoire_status_message("".into());
                w.set_grimoire_status_is_error(false);
            }
        });
    }

    // 4. Criar Novo Grimório em Disco
    {
        let app_weak = app_weak.clone();
        let grimoire_arc = Arc::clone(&grimoire_arc);
        let state_arc = Arc::clone(&state_arc);
        let editor_arc = Arc::clone(&editor_arc);
        let tab_arc = Arc::clone(&tab_arc);

        app.on_create_grimoire_requested(move |name, parent_path| {
            let name_str = name.trim();
            let parent_str = parent_path.trim();

            if let Ok(mut gm) = grimoire_arc.lock() {
                let parent_dir = std::path::Path::new(parent_str);
                match gm.create_grimoire(parent_dir, name_str) {
                    Ok(created) => {
                        let grims = to_slint_grimoires(gm.known_grimoires(), Some(&created.id));
                        let scanned = gm.scan_active_grimoire_relative_paths();

                        if let Ok(mut st) = state_arc.lock() {
                            st.vault_name = created.name.clone();
                            st.vault_path = created.path.to_string_lossy().to_string();
                            st.entries.clear();
                            st.populate_from_paths(&scanned);

                            // Seleciona a nota de boas-vindas
                            let welcome_content = std::fs::read_to_string(created.path.join("Boas-vindas ao Grimório.md")).unwrap_or_default();
                            st.select_note("Boas-vindas ao Grimório.md", &welcome_content);

                            if let Some(w) = app_weak.upgrade() {
                                w.set_vault_name(created.name.as_str().into());
                                w.set_file_tree(ModelRc::new(VecModel::from(to_slint_tree(&st.visible_tree_items()))));
                                w.set_active_note_title("Boas-vindas ao Grimório".into());
                                w.set_active_note_icon("📖".into());
                                w.set_active_note_content(welcome_content.as_str().into());
                                w.set_word_count(st.word_count() as i32);
                                w.set_char_count(st.char_count() as i32);
                            }

                            if let Ok(mut ed) = editor_arc.lock() {
                                ed.set_content(&welcome_content);
                                if let Some(w) = app_weak.upgrade() {
                                    let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                                    w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                                }
                            }

                            if let Ok(mut tm) = tab_arc.lock() {
                                *tm = TabManager::new();
                                tm.open_note_with_icon("Boas-vindas ao Grimório.md", "Boas-vindas ao Grimório", Some("📖".to_string()));
                                if let Some(w) = app_weak.upgrade() {
                                    let tabs = to_slint_tabs(tm.active_pane());
                                    w.set_tabs(ModelRc::new(VecModel::from(tabs)));
                                }
                            }
                        }

                        if let Some(w) = app_weak.upgrade() {
                            w.set_grimoires_list(ModelRc::new(VecModel::from(grims)));
                            w.set_grimoire_modal_open(false);
                            w.set_grimoire_status_message("".into());
                        }
                        info!("Novo Grimório '{}' criado e ativado com sucesso.", created.name);
                    }
                    Err(err) => {
                        if let Some(w) = app_weak.upgrade() {
                            w.set_grimoire_status_message(err.as_str().into());
                            w.set_grimoire_status_is_error(true);
                        }
                    }
                }
            }
        });
    }

    // 5. Abrir Pasta Existente como Grimório
    {
        let app_weak = app_weak.clone();
        let grimoire_arc = Arc::clone(&grimoire_arc);
        let state_arc = Arc::clone(&state_arc);
        let editor_arc = Arc::clone(&editor_arc);
        let tab_arc = Arc::clone(&tab_arc);

        app.on_open_existing_grimoire_requested(move |path_slint| {
            let path_str = path_slint.trim();
            if let Ok(mut gm) = grimoire_arc.lock() {
                let target_path = std::path::Path::new(path_str);
                match gm.open_existing_grimoire(target_path) {
                    Ok(opened) => {
                        let grims = to_slint_grimoires(gm.known_grimoires(), Some(&opened.id));
                        let scanned = gm.scan_active_grimoire_relative_paths();

                        if let Ok(mut st) = state_arc.lock() {
                            st.vault_name = opened.name.clone();
                            st.vault_path = opened.path.to_string_lossy().to_string();
                            st.entries.clear();
                            st.populate_from_paths(&scanned);

                            let first_note = scanned.first().cloned();
                            let content = if let Some(ref note_rel) = first_note {
                                std::fs::read_to_string(opened.path.join(note_rel)).unwrap_or_default()
                            } else {
                                String::new()
                            };

                            if let Some(ref note_rel) = first_note {
                                st.select_note(note_rel, &content);
                            }

                            if let Some(w) = app_weak.upgrade() {
                                w.set_vault_name(opened.name.as_str().into());
                                w.set_file_tree(ModelRc::new(VecModel::from(to_slint_tree(&st.visible_tree_items()))));
                                if first_note.is_some() {
                                    w.set_active_note_title(st.active_note_title.as_str().into());
                                    w.set_active_note_content(content.as_str().into());
                                }
                            }

                            if let Ok(mut ed) = editor_arc.lock() {
                                ed.set_content(&content);
                                if let Some(w) = app_weak.upgrade() {
                                    let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                                    w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                                }
                            }

                            if let Ok(mut tm) = tab_arc.lock() {
                                *tm = TabManager::new();
                                if let Some(ref note_rel) = first_note {
                                    tm.open_note_with_icon(note_rel, note_rel.trim_end_matches(".md"), Some("📄".to_string()));
                                }
                                if let Some(w) = app_weak.upgrade() {
                                    let tabs = to_slint_tabs(tm.active_pane());
                                    w.set_tabs(ModelRc::new(VecModel::from(tabs)));
                                }
                            }
                        }

                        if let Some(w) = app_weak.upgrade() {
                            w.set_grimoires_list(ModelRc::new(VecModel::from(grims)));
                            w.set_grimoire_modal_open(false);
                            w.set_grimoire_status_message("".into());
                        }
                        info!("Grimório existente '{}' aberto e carregado com sucesso.", opened.name);
                    }
                    Err(err) => {
                        if let Some(w) = app_weak.upgrade() {
                            w.set_grimoire_status_message(err.as_str().into());
                            w.set_grimoire_status_is_error(true);
                        }
                    }
                }
            }
        });
    }

    // 6. Selecionar Grimório da Lista de Conhecidos
    {
        let app_weak = app_weak.clone();
        let grimoire_arc = Arc::clone(&grimoire_arc);
        let state_arc = Arc::clone(&state_arc);
        let editor_arc = Arc::clone(&editor_arc);
        let tab_arc = Arc::clone(&tab_arc);

        app.on_grimoire_selected(move |id_slint| {
            let id_str = id_slint.as_str();
            let mut target_path = None;

            if let Ok(gm) = grimoire_arc.lock() {
                if let Some(item) = gm.known_grimoires().iter().find(|g| g.id == id_str) {
                    target_path = Some(item.path.clone());
                }
            }

            if let Some(path) = target_path {
                if let Ok(mut gm) = grimoire_arc.lock() {
                    if let Ok(opened) = gm.open_existing_grimoire(&path) {
                        let grims = to_slint_grimoires(gm.known_grimoires(), Some(&opened.id));
                        let scanned = gm.scan_active_grimoire_relative_paths();

                        if let Ok(mut st) = state_arc.lock() {
                            st.vault_name = opened.name.clone();
                            st.vault_path = opened.path.to_string_lossy().to_string();
                            st.entries.clear();
                            st.populate_from_paths(&scanned);

                            let first_note = scanned.first().cloned();
                            let content = if let Some(ref note_rel) = first_note {
                                std::fs::read_to_string(opened.path.join(note_rel)).unwrap_or_default()
                            } else {
                                String::new()
                            };

                            if let Some(ref note_rel) = first_note {
                                st.select_note(note_rel, &content);
                            }

                            if let Some(w) = app_weak.upgrade() {
                                w.set_vault_name(opened.name.as_str().into());
                                w.set_file_tree(ModelRc::new(VecModel::from(to_slint_tree(&st.visible_tree_items()))));
                                if first_note.is_some() {
                                    w.set_active_note_title(st.active_note_title.as_str().into());
                                    w.set_active_note_content(content.as_str().into());
                                }
                            }

                            if let Ok(mut ed) = editor_arc.lock() {
                                ed.set_content(&content);
                                if let Some(w) = app_weak.upgrade() {
                                    let ast = to_slint_ast_blocks(&ed.generate_render_blocks());
                                    w.set_ast_blocks(ModelRc::new(VecModel::from(ast)));
                                }
                            }

                            if let Ok(mut tm) = tab_arc.lock() {
                                *tm = TabManager::new();
                                if let Some(ref note_rel) = first_note {
                                    tm.open_note_with_icon(note_rel, note_rel.trim_end_matches(".md"), Some("📄".to_string()));
                                }
                                if let Some(w) = app_weak.upgrade() {
                                    let tabs = to_slint_tabs(tm.active_pane());
                                    w.set_tabs(ModelRc::new(VecModel::from(tabs)));
                                }
                            }
                        }

                        if let Some(w) = app_weak.upgrade() {
                            w.set_grimoires_list(ModelRc::new(VecModel::from(grims)));
                            w.set_grimoire_modal_open(false);
                        }
                        info!("Grimório alternado para '{}'.", opened.name);
                    }
                }
            }
        });
    }

    // Callbacks de Navegação Móvel (Fase 18)
    // 1. Alternar Gaveta Lateral Móvel (Drawer)
    {
        let app_weak = app_weak.clone();
        let state_arc = Arc::clone(&state_arc);
        app.on_toggle_mobile_drawer(move || {
            if let Ok(mut st) = state_arc.lock() {
                st.toggle_mobile_drawer();
                let is_open = st.mobile_drawer_open;
                if let Some(w) = app_weak.upgrade() {
                    w.set_mobile_drawer_open(is_open);
                }
            }
        });
    }

    // 2. Fechar Gaveta Lateral Móvel (Drawer)
    {
        let app_weak = app_weak.clone();
        let state_arc = Arc::clone(&state_arc);
        app.on_close_mobile_drawer(move || {
            if let Ok(mut st) = state_arc.lock() {
                st.close_mobile_drawer();
                if let Some(w) = app_weak.upgrade() {
                    w.set_mobile_drawer_open(false);
                }
            }
        });
    }

    // 3. Selecionar Aba Notas (Mobile)
    {
        let app_weak = app_weak.clone();
        app.on_mobile_select_note_tab(move || {
            if let Some(w) = app_weak.upgrade() {
                w.set_is_graph_view(false);
                w.set_is_canvas_view(false);
            }
        });
    }

    // 4. Selecionar Aba Grafo (Mobile)
    {
        let app_weak = app_weak.clone();
        let graph_arc = Arc::clone(&graph_arc);
        app.on_mobile_select_graph_tab(move || {
            if let Some(w) = app_weak.upgrade() {
                w.set_is_canvas_view(false);
                w.set_is_graph_view(true);
                if let Ok(mut gc) = graph_arc.lock() {
                    gc.wake_up();
                    for _ in 0..20 {
                        gc.step();
                    }
                    let nodes = to_slint_graph_nodes(&gc.get_visual_nodes(400.0, 300.0));
                    let edges = to_slint_graph_edges(&gc.get_visual_edges(400.0, 300.0));
                    w.set_graph_nodes(ModelRc::new(VecModel::from(nodes)));
                    w.set_graph_edges(ModelRc::new(VecModel::from(edges)));
                    w.set_graph_is_sleeping(gc.is_sleeping());
                }
            }
        });
    }

    // 5. Selecionar Aba Membrana (Mobile)
    {
        let app_weak = app_weak.clone();
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_mobile_select_canvas_tab(move || {
            if let Some(w) = app_weak.upgrade() {
                w.set_is_graph_view(false);
                w.set_is_canvas_view(true);
                if let Ok(cc) = canvas_arc.lock() {
                    let (nodes, edges) = cc.to_visual_models();
                    w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                    w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                    w.set_canvas_zoom_level(cc.zoom);
                    w.set_canvas_node_count(cc.canvas_data.node_count() as i32);
                    w.set_canvas_edge_count(cc.canvas_data.edge_count() as i32);
                }
            }
        });
    }

    // Callbacks de Multi-Touch, Gestos e Teclado Virtual (Fase 19)
    // 1. Gesto Pinch-to-Zoom no Grafo 2D
    {
        let app_weak = app_weak.clone();
        let graph_arc = Arc::clone(&graph_arc);
        app.on_graph_pinch_zoomed(move |factor, focus_x, focus_y| {
            if let Ok(mut gc) = graph_arc.lock() {
                gc.pinch_zoom(factor, focus_x, focus_y);
                if let Some(w) = app_weak.upgrade() {
                    let nodes = to_slint_graph_nodes(&gc.get_visual_nodes(400.0, 300.0));
                    let edges = to_slint_graph_edges(&gc.get_visual_edges(400.0, 300.0));
                    w.set_graph_nodes(ModelRc::new(VecModel::from(nodes)));
                    w.set_graph_edges(ModelRc::new(VecModel::from(edges)));
                }
            }
        });
    }

    // 2. Gesto Pinch-to-Zoom na Membrana (Canvas 2D)
    {
        let app_weak = app_weak.clone();
        let canvas_arc = Arc::clone(&canvas_arc);
        app.on_canvas_pinch_zoomed(move |factor, focus_x, focus_y| {
            if let Ok(mut cc) = canvas_arc.lock() {
                cc.pinch_zoom(factor, focus_x, focus_y);
                if let Some(w) = app_weak.upgrade() {
                    let (nodes, edges) = cc.to_visual_models();
                    w.set_canvas_nodes(ModelRc::new(VecModel::from(to_slint_canvas_nodes(&nodes))));
                    w.set_canvas_edges(ModelRc::new(VecModel::from(to_slint_canvas_edges(&edges))));
                    w.set_canvas_zoom_level(cc.zoom);
                }
            }
        });
    }

    // 3. Compensação de Inset para Teclado Virtual (IME)
    {
        let app_weak = app_weak.clone();
        let state_arc = Arc::clone(&state_arc);
        app.on_set_ime_bottom_inset(move |inset_len| {
            if let Ok(mut st) = state_arc.lock() {
                st.set_ime_bottom_inset(inset_len);
                if let Some(w) = app_weak.upgrade() {
                    w.set_ime_bottom_inset(inset_len);
                }
            }
        });
    }

    // Suporte a modo headless para testes e CI
    if std::env::var("GNOSIS_HEADLESS").is_ok() {
        info!("Modo headless detectado. Inicialização completa com Temas Místicos validada.");
        return Ok(());
    }

    runtime::run_or_fallback_to_software(|| app.run())?;

    Ok(())
}
