//! Orquestrador headless unificado (`GnosisEngine`) em 100% Safe Rust.
//!
//! Centraliza o ciclo de vida de Grimórios, abas, editor contínuo (`DocumentEditor`),
//! grafo 2D, membrana (`.canvas`/`.membrana`), temas dinâmicos, configurações,
//! busca rápida e sincronização P2P, sem nenhuma dependência de toolkit visual.

use crate::canvas_renderer::{CanvasPalette, SoftwareCanvas2D};
use crate::canvas_view::CanvasViewController;
use crate::document_editor::{DocumentEditor, DocumentKeyOutcome, DocumentThemeColors};
use crate::editor::EditorController;
use crate::graph_view::GraphViewController;
use crate::grimoire::GrimoireManager;
use crate::quick_switcher::{QuickMode, QuickSwitcherManager};
use crate::runtime::{
    load_confirm_before_delete, load_renderer_preference, save_confirm_before_delete,
    save_renderer_preference, RenderBackendMode,
};
use crate::settings::SettingsController;
use crate::state::{AppState, TreeItemModel};
use crate::sticker_picker::StickerPickerController;
use crate::sync_dialog::SyncDialogController;
use crate::tabs::TabManager;
use crate::theme::{ThemeColors, ThemeManager};
use crate::touch::{TouchAction, TouchGestureTracker};
use gnosis_core::path::DocumentKind;
use gnosis_graph::model::{EdgeType, KnowledgeGraph, NodeType};

/// Categoria de conteúdo hospedado em uma aba do workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineTabKind {
    Document,
    Graph,
    Membrane,
    PluginRml,
    PluginViewport,
}

/// Descritor agnóstico de uma aba aberta para consumo da camada de UI (C++/RmlUi).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineTabDescriptor {
    pub id: String,
    pub title: String,
    pub path: String,
    pub icon: String,
    pub kind: EngineTabKind,
    pub is_active: bool,
    pub is_dirty: bool,
    pub payload_id: String,
}

/// Evento de entrada normalizado vindo de qualquer host visual (SDL3/RmlUi).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EngineViewportInput {
    /// 0=Move, 1=Down, 2=Up, 3=Scroll, 4=KeyDown, 5=KeyUp
    pub kind: u8,
    pub x: f32,
    pub y: f32,
    pub dx: f32,
    pub dy: f32,
    pub button_or_key: u32,
    /// Bitmask: Shift=1, Ctrl=2, Alt=4
    pub modifiers: u8,
}

/// Item do Quick Switcher / Paleta de Comandos para a UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineQuickItemDto {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub icon: String,
    pub action_id: String,
    pub is_selected: bool,
}

/// Snapshot de configurações do usuário para a UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineSettingsDto {
    pub font_size: u32,
    pub tab_size: u32,
    pub line_wrapping: bool,
    pub default_live_preview: bool,
    pub compact_mode: bool,
    pub confirm_before_delete: bool,
    pub renderer_mode: String,
    pub theme_name: String,
    pub version: String,
}

/// Metadados de um Grimório conhecido para o modal de Grimórios.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineGrimoireDto {
    pub name: String,
    pub path: String,
    pub is_active: bool,
}

/// Item de sticker para o modal de Stickers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineStickerDto {
    pub id: String,
    pub name: String,
    pub category: String,
    pub glyph: String,
}

/// Estado resumido do diálogo de sincronização P2P.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineSyncStatusDto {
    pub room_code: String,
    pub is_connected: bool,
    pub status_message: String,
    pub peer_count: usize,
}

/// Modo ativo do `CustomViewport` principal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineViewMode {
    Document,
    Graph,
    Membrane,
}

/// Motor central headless do Gnosis (100% Safe Rust).
pub struct GnosisEngine {
    pub theme_mgr: ThemeManager,
    pub grimoire_mgr: GrimoireManager,
    pub state: AppState,
    pub tab_mgr: TabManager,
    pub doc_editor: DocumentEditor,
    pub editor_ctrl: EditorController,
    pub quick_mgr: QuickSwitcherManager,
    pub settings_ctrl: SettingsController,
    pub sticker_ctrl: StickerPickerController,
    pub sync_ctrl: SyncDialogController,
    pub graph_ctrl: GraphViewController,
    pub canvas_ctrl: CanvasViewController,
    pub canvas_renderer: SoftwareCanvas2D,
    pub view_mode: EngineViewMode,
    pub last_viewport_w: f32,
    pub last_viewport_h: f32,
    pub last_mouse_x: f32,
    pub last_mouse_y: f32,
    pub graph_selected_node_id: Option<String>,
    pub graph_connecting_source: Option<String>,
    pub canvas_connecting_source: Option<String>,
    pub touch_tracker: TouchGestureTracker,
    pub sticker_modal_open: bool,
    pub last_action_log: String,
    pub pending_clipboard_out: Option<String>,
}

impl GnosisEngine {
    /// Inicializa o motor do Gnosis carregando o Grimório ativo (ou fallback demonstrativo).
    pub fn new(grimoire_hint: &str) -> Self {
        let theme_mgr = ThemeManager::new();
        let mut grimoire_mgr = GrimoireManager::default();

        if !grimoire_hint.trim().is_empty() {
            let hint_path = std::path::Path::new(grimoire_hint);
            if hint_path.exists() && hint_path.is_dir() {
                let _ = grimoire_mgr.open_existing_grimoire(hint_path);
            }
        }

        let (initial_name, initial_path) = if let Some(active) = grimoire_mgr.active_grimoire() {
            (
                active.name.clone(),
                active.path.to_string_lossy().to_string(),
            )
        } else {
            ("Meu Grimório".to_string(), "vault".to_string())
        };

        let mut state = AppState::new(initial_name, initial_path);
        let scanned = grimoire_mgr.scan_active_grimoire_relative_paths();
        if !scanned.is_empty() {
            state.populate_from_paths(scanned);
        } else {
            state.populate_from_paths([
                "00_Inbox/Ideias Rápidas.md",
                "01_Projetos/Rust/Gnosis Core.md",
                "02_Estudos/Grafos e Física 2D.md",
                "Diário de Bordo.md",
            ]);
        }

        let sample_markdown = "# Gnosis Core\n\nBem-vindo ao **Gnosis** com Core 100% em *Safe Rust* e UI nativa!\n\n- [[00_Inbox/Ideias Rápidas.md]]\n- `Ctrl+Shift+T` para alternar temas.";

        let mut tab_mgr = TabManager::new();
        let mut initial_content = sample_markdown.to_string();
        let mut initial_note_path = "01_Projetos/Rust/Gnosis Core.md".to_string();
        let mut initial_note_title = "Gnosis Core".to_string();

        if let Some(first_file) = state.entries.iter().find(|e| !e.is_folder) {
            initial_note_path = first_file.path.clone();
            initial_note_title = first_file.name.clone();
            if let Ok(content) = grimoire_mgr.read_entry_text(&initial_note_path) {
                initial_content = content;
            }
        }

        tab_mgr.open_note_with_icon(
            &initial_note_path,
            &initial_note_title,
            Some("🧠".to_string()),
        );

        let mut doc_editor = DocumentEditor::new(15.0);
        doc_editor.set_text(&initial_content);
        let editor_ctrl = EditorController::new(&initial_note_path, &initial_content);

        let mut quick_mgr = QuickSwitcherManager::new();
        for entry in &state.entries {
            if !entry.is_folder {
                quick_mgr.register_note(&entry.path, &entry.name);
            }
        }

        let mut knowledge_graph = KnowledgeGraph::new();
        for entry in &state.entries {
            if !entry.is_folder {
                knowledge_graph.add_or_update_node(&entry.path, &entry.name, NodeType::Note, None);
            }
        }
        knowledge_graph.add_or_update_node("#rust", "Rust Tag", NodeType::Tag, None);
        let _ = knowledge_graph.add_edge(
            &initial_note_path,
            "#rust",
            EdgeType::TagRelation,
            None,
            0.5,
        );

        let mut graph_ctrl = GraphViewController::new(knowledge_graph);
        for _ in 0..30 {
            graph_ctrl.step();
        }

        Self {
            theme_mgr,
            grimoire_mgr,
            state,
            tab_mgr,
            doc_editor,
            editor_ctrl,
            quick_mgr,
            settings_ctrl: SettingsController::new(),
            sticker_ctrl: StickerPickerController::new(),
            sync_ctrl: SyncDialogController::new(),
            graph_ctrl,
            canvas_ctrl: CanvasViewController::with_default_demo(),
            canvas_renderer: SoftwareCanvas2D::new(),
            view_mode: EngineViewMode::Document,
            last_viewport_w: 800.0,
            last_viewport_h: 600.0,
            last_mouse_x: 0.0,
            last_mouse_y: 0.0,
            graph_selected_node_id: None,
            graph_connecting_source: None,
            canvas_connecting_source: None,
            touch_tracker: TouchGestureTracker::new(),
            sticker_modal_open: false,
            last_action_log: String::new(),
            pending_clipboard_out: None,
        }
    }

    /// Lista todas as abas abertas no painel ativo com descritores prontos para a UI.
    pub fn list_tabs(&self) -> Vec<EngineTabDescriptor> {
        let pane = self.tab_mgr.active_pane();
        pane.tabs
            .iter()
            .enumerate()
            .map(|(idx, tab)| {
                let kind = match DocumentKind::from_path_str(&tab.path) {
                    DocumentKind::Canvas | DocumentKind::Membrana => EngineTabKind::Membrane,
                    _ => EngineTabKind::Document,
                };
                EngineTabDescriptor {
                    id: tab.id.clone(),
                    title: tab.title.clone(),
                    path: tab.path.clone(),
                    icon: tab.icon.clone().unwrap_or_default(),
                    kind,
                    is_active: idx == pane.active_tab_index,
                    is_dirty: tab.is_modified,
                    payload_id: tab.path.clone(),
                }
            })
            .collect()
    }

    /// Abre ou foca uma nota/membrana no painel ativo e atualiza o editor.
    pub fn open_note_tab(&mut self, path: &str) -> EngineTabDescriptor {
        let clean_name = path
            .rsplit('/')
            .next()
            .unwrap_or(path)
            .trim_end_matches(".md")
            .trim_end_matches(".canvas")
            .trim_end_matches(".membrana")
            .to_string();

        let kind = match DocumentKind::from_path_str(path) {
            DocumentKind::Canvas | DocumentKind::Membrana => EngineTabKind::Membrane,
            _ => EngineTabKind::Document,
        };

        let icon = if kind == EngineTabKind::Membrane {
            Some("📜".to_string())
        } else {
            None
        };

        self.tab_mgr.open_note_with_icon(path, &clean_name, icon.clone());

        if kind == EngineTabKind::Document {
            self.view_mode = EngineViewMode::Document;
            let content = self
                .grimoire_mgr
                .read_entry_text(path)
                .unwrap_or_else(|_| format!("# {clean_name}\n\n"));
            self.state.select_note(path, &content);
            self.doc_editor.set_text(&content);
            self.editor_ctrl = EditorController::new(path, &content);
        } else {
            self.view_mode = EngineViewMode::Membrane;
            self.state.select_note(path, "");
            if let Some(active) = self.grimoire_mgr.active_grimoire() {
                let full_path = active.path.join(path);
                let _ = self.canvas_ctrl.load_from_file(&full_path);
            } else if let Ok(json) = self.grimoire_mgr.read_entry_text(path) {
                let _ = self.canvas_ctrl.load_from_json(&json);
            }
        }

        let pane = self.tab_mgr.active_pane();
        let active_id = pane
            .active_tab()
            .map(|t| t.id.clone())
            .unwrap_or_else(|| path.to_string());

        EngineTabDescriptor {
            id: active_id,
            title: clean_name,
            path: path.to_string(),
            icon: icon.unwrap_or_default(),
            kind,
            is_active: true,
            is_dirty: false,
            payload_id: path.to_string(),
        }
    }

    /// Fecha uma aba pelo ID (ou caminho).
    pub fn close_tab(&mut self, tab_id: &str) {
        let idx_opt = self
            .tab_mgr
            .active_pane()
            .tabs
            .iter()
            .position(|t| t.id == tab_id || t.path == tab_id);
        if let Some(idx) = idx_opt {
            self.tab_mgr.active_pane_mut().close_tab(idx);
            if let Some(active) = self.tab_mgr.active_pane().active_tab() {
                let p = active.path.clone();
                let _ = self.open_note_tab(&p);
            }
        }
    }

    /// Seleciona e ativa uma aba pelo ID (ou caminho).
    pub fn select_tab(&mut self, tab_id: &str) {
        let idx_opt = self
            .tab_mgr
            .active_pane()
            .tabs
            .iter()
            .position(|t| t.id == tab_id || t.path == tab_id);
        if let Some(idx) = idx_opt {
            self.tab_mgr.active_pane_mut().select_tab(idx);
            if let Some(active) = self.tab_mgr.active_pane().active_tab() {
                let p = active.path.clone();
                let _ = self.open_note_tab(&p);
            }
        }
    }

    /// Navega para a nota anterior no histórico.
    pub fn go_back(&mut self) -> bool {
        if let Some(prev) = self.tab_mgr.history.go_back().map(|s| s.to_string()) {
            let _ = self.open_note_tab(&prev);
            true
        } else {
            false
        }
    }

    /// Navega para a próxima nota no histórico.
    pub fn go_forward(&mut self) -> bool {
        if let Some(next) = self.tab_mgr.history.go_forward().map(|s| s.to_string()) {
            let _ = self.open_note_tab(&next);
            true
        } else {
            false
        }
    }

    pub fn can_go_back(&self) -> bool {
        self.tab_mgr.history.can_go_back()
    }

    pub fn can_go_forward(&self) -> bool {
        self.tab_mgr.history.can_go_forward()
    }

    /// Alterna o modo Split View entre painel único e dividido horizontalmente.
    pub fn toggle_split_view(&mut self) -> bool {
        use crate::tabs::SplitDirection;
        if self.tab_mgr.split_direction == SplitDirection::Single {
            self.tab_mgr.set_split(SplitDirection::Horizontal);
            true
        } else {
            self.tab_mgr.set_split(SplitDirection::Single);
            false
        }
    }

    pub fn is_split_view(&self) -> bool {
        self.tab_mgr.split_direction != crate::tabs::SplitDirection::Single
    }

    /// Alterna a visibilidade da barra lateral.
    pub fn toggle_sidebar(&mut self) -> bool {
        self.state.toggle_sidebar();
        !self.state.sidebar_collapsed
    }

    pub fn is_sidebar_open(&self) -> bool {
        !self.state.sidebar_collapsed
    }

    /// Expande ou recolhe uma pasta na árvore da barra lateral.
    pub fn toggle_folder(&mut self, path: &str) {
        self.state.toggle_folder(path);
    }

    /// Recarrega a árvore de arquivos a partir do Grimório ativo no disco.
    pub fn refresh_file_tree(&mut self) {
        let (files, folders) = self.grimoire_mgr.scan_active_grimoire_entries();
        if !files.is_empty() || !folders.is_empty() {
            self.state.populate_from_paths(files);
            for folder in folders {
                let _ = self.state.create_folder(None, &folder);
            }
            self.quick_mgr = QuickSwitcherManager::new();
            for entry in &self.state.entries {
                if !entry.is_folder {
                    self.quick_mgr.register_note(&entry.path, &entry.name);
                }
            }
        }
    }

    /// Cria uma nova nota Markdown no Grimório ativo (ou na pasta informada) e abre uma aba.
    pub fn create_new_note(&mut self, folder_prefix: &str) -> EngineTabDescriptor {
        let prefix = folder_prefix.trim().trim_matches('/');
        let existing: Vec<String> = self.state.entries.iter().map(|e| e.path.clone()).collect();
        let mut idx = 1usize;
        let candidate = loop {
            let base = if idx == 1 {
                "Sem Título.md".to_string()
            } else {
                format!("Sem Título {idx}.md")
            };
            let rel = if prefix.is_empty() {
                base
            } else {
                format!("{prefix}/{base}")
            };
            if !existing.iter().any(|p| p == &rel) {
                break rel;
            }
            idx += 1;
        };

        let title = candidate
            .rsplit('/')
            .next()
            .unwrap_or(&candidate)
            .trim_end_matches(".md")
            .to_string();
        let initial = format!("# {title}\n\n");

        if self.grimoire_mgr.active_grimoire().is_some() {
            let _ = self.grimoire_mgr.create_note_in_active(&candidate, &initial);
            self.refresh_file_tree();
        } else {
            let mut paths: Vec<String> = existing;
            paths.push(candidate.clone());
            self.state.populate_from_paths(paths);
        }

        self.open_note_tab(&candidate)
    }

    /// Cria uma nova pasta no Grimório ativo.
    pub fn create_new_folder(&mut self, parent_prefix: &str) -> bool {
        let prefix = parent_prefix.trim().trim_matches('/');
        let existing: Vec<String> = self.state.entries.iter().map(|e| e.path.clone()).collect();
        let mut idx = 1usize;
        let candidate = loop {
            let base = if idx == 1 {
                "Nova Pasta".to_string()
            } else {
                format!("Nova Pasta {idx}")
            };
            let rel = if prefix.is_empty() {
                base
            } else {
                format!("{prefix}/{base}")
            };
            if !existing.iter().any(|p| p == &rel) {
                break rel;
            }
            idx += 1;
        };

        if self.grimoire_mgr.active_grimoire().is_some() {
            if self.grimoire_mgr.create_folder_in_active(&candidate).is_ok() {
                self.refresh_file_tree();
                return true;
            }
            return false;
        }
        let parent_opt = if prefix.is_empty() { None } else { Some(prefix) };
        let base_name = candidate.rsplit('/').next().unwrap_or(&candidate);
        self.state.create_folder(parent_opt, base_name).is_ok()
    }

    /// Cria uma nova Membrana (`.membrana`) no Grimório ativo e abre uma aba.
    pub fn create_new_membrane(&mut self, folder_prefix: &str) -> EngineTabDescriptor {
        let prefix = folder_prefix.trim().trim_matches('/');
        let existing: Vec<String> = self.state.entries.iter().map(|e| e.path.clone()).collect();
        let mut idx = 1usize;
        let candidate = loop {
            let base = if idx == 1 {
                "Nova Membrana.membrana".to_string()
            } else {
                format!("Nova Membrana {idx}.membrana")
            };
            let rel = if prefix.is_empty() {
                base
            } else {
                format!("{prefix}/{base}")
            };
            if !existing.iter().any(|p| p == &rel) {
                break rel;
            }
            idx += 1;
        };

        let starter_canvas = CanvasViewController::with_default_demo()
            .canvas_data
            .to_json_pretty()
            .unwrap_or_else(|_| "{\n  \"nodes\": [],\n  \"edges\": []\n}\n".to_string());
        if self.grimoire_mgr.active_grimoire().is_some() {
            let _ = self
                .grimoire_mgr
                .create_membrane_in_active(&candidate, &starter_canvas);
            self.refresh_file_tree();
        } else {
            let mut paths: Vec<String> = existing;
            paths.push(candidate.clone());
            self.state.populate_from_paths(paths);
        }

        self.open_note_tab(&candidate)
    }

    /// Remove uma nota ou pasta do Grimório ativo e fecha abas correspondentes.
    pub fn delete_entry(&mut self, path: &str) -> bool {
        let ok = if self.grimoire_mgr.active_grimoire().is_some() {
            let res = self.grimoire_mgr.delete_entry_in_active(path).is_ok();
            if res {
                self.refresh_file_tree();
            }
            res
        } else {
            let before = self.state.entries.len();
            self.state.entries.retain(|e| e.path != path);
            self.state.entries.len() < before
        };
        if ok {
            self.close_tab(path);
        }
        ok
    }

    pub fn word_count(&self) -> usize {
        self.state.word_count()
    }

    pub fn char_count(&self) -> usize {
        self.state.char_count()
    }

    pub fn confirm_before_delete(&self) -> bool {
        load_confirm_before_delete()
    }

    pub fn set_confirm_before_delete(&mut self, confirm: bool) {
        let _ = save_confirm_before_delete(confirm);
    }

    /// Retorna os itens visíveis da árvore de arquivos para a Sidebar.
    pub fn visible_tree_items(&self) -> Vec<TreeItemModel> {
        self.state.visible_tree_items()
    }

    /// Retorna o nome do Grimório ativo.
    pub fn vault_name(&self) -> &str {
        &self.state.vault_name
    }

    /// Retorna o nome do tema ativo.
    pub fn active_theme_name(&self) -> &str {
        &self.theme_mgr.active_theme().name
    }

    /// Retorna a preferência de renderizador salva (`"auto"`, `"gpu"` ou `"software"`).
    pub fn renderer_preference(&self) -> &'static str {
        load_renderer_preference().as_str()
    }

    /// Atualiza e persiste a preferência de renderizador em `runtime.json`.
    pub fn set_renderer_preference(&mut self, mode: &str) -> &'static str {
        let parsed = RenderBackendMode::from_str_lossy(mode);
        let _ = save_renderer_preference(parsed);
        parsed.as_str()
    }

    /// Alterna para o próximo tema místico (`Abyss` -> `Aether` -> `Arcana` -> `Boreas`).
    pub fn cycle_theme(&mut self) -> String {
        self.theme_mgr.cycle_next();
        self.theme_mgr.active_theme().name.clone()
    }

    /// Gera folha de estilo `.rcss` válida para o RmlUi com tokens cromáticos do tema ativo.
    pub fn active_theme_rcss(&self) -> String {
        let t = self.theme_mgr.active_theme();
        format!(
            "/* Gnosis Theme: {} */\n\
            body {{\n\
                background-color: {};\n\
                color: {};\n\
            }}\n\
            div, span, p, h1, input {{\n\
                color: {};\n\
            }}\n\
            .sidebar {{\n\
                background-color: {};\n\
                border-right-width: 1px;\n\
                border-right-color: {};\n\
            }}\n\
            .surface {{\n\
                background-color: {};\n\
                border-width: 1px;\n\
                border-color: {};\n\
            }}\n\
            .surface:hover {{\n\
                background-color: {};\n\
            }}\n\
            .surface.active {{\n\
                background-color: {};\n\
            }}\n\
            .text-secondary {{ color: {}; }}\n\
            .text-muted {{ color: {}; }}\n\
            .accent {{ color: {}; }}\n\
            .accent-bg {{ background-color: {}; }}\n\
            .status-success {{ color: {}; }}\n\
            .status-warning {{ color: {}; }}\n\
            .status-danger {{ color: {}; }}\n",
            t.name,
            t.background,
            t.text_primary,
            t.text_primary,
            t.sidebar_bg,
            t.border,
            t.surface,
            t.border,
            t.surface_hover,
            t.surface_active,
            t.text_secondary,
            t.text_muted,
            t.accent,
            t.accent,
            t.success,
            t.warning,
            t.danger
        )
    }

    /// Renderiza o viewport ativo em buffer RGBA8 (100% CPU) para o `CustomViewport` do C++.
    pub fn render_software_viewport(
        &mut self,
        tab_id: &str,
        width: u32,
        height: u32,
        _dt_secs: f32,
        out_rgba: &mut Vec<u8>,
    ) -> bool {
        if width == 0 || height == 0 {
            return false;
        }
        if tab_id == "__qr__" {
            return self.render_qr_viewport(width, height, out_rgba);
        }
        self.last_viewport_w = width as f32;
        self.last_viewport_h = height as f32;

        match self.view_mode {
            EngineViewMode::Document => {
                self.doc_editor.set_viewport(width as f32, height as f32);
                let theme = theme_to_document_colors(self.theme_mgr.active_theme());
                let (rw, rh) = self.doc_editor.render_to_rgba8(theme, out_rgba);
                rw > 0 && rh > 0
            }
            EngineViewMode::Graph => {
                if !self.graph_ctrl.is_sleeping() {
                    self.graph_ctrl.step();
                }
                let cx = width as f32 * 0.5;
                let cy = height as f32 * 0.5;
                let nodes = self.graph_ctrl.get_visual_nodes(cx, cy);
                let edges = self.graph_ctrl.get_visual_edges(cx, cy);
                let palette = theme_to_canvas_palette(self.theme_mgr.active_theme());
                self.canvas_renderer.render_graph(
                    width,
                    height,
                    &nodes,
                    &edges,
                    self.graph_selected_node_id.as_deref(),
                    self.graph_connecting_source.as_deref(),
                    palette,
                    out_rgba,
                );
                true
            }
            EngineViewMode::Membrane => {
                let (nodes, edges) = self.canvas_ctrl.to_visual_models();
                let palette = theme_to_canvas_palette(self.theme_mgr.active_theme());
                self.canvas_renderer.render_membrane(
                    width,
                    height,
                    &nodes,
                    &edges,
                    self.canvas_connecting_source.as_deref(),
                    palette,
                    out_rgba,
                );
                true
            }
        }
    }

    /// Alterna o modo do viewport (`"document"`, `"graph"`, `"membrane"`).
    pub fn set_view_mode(&mut self, mode: &str) -> &'static str {
        self.view_mode = match mode.trim().to_ascii_lowercase().as_str() {
            "graph" => {
                self.graph_ctrl.wake_up();
                EngineViewMode::Graph
            }
            "membrane" | "canvas" => EngineViewMode::Membrane,
            _ => EngineViewMode::Document,
        };
        self.view_mode_str()
    }

    /// Retorna o modo de visualização atual (`"document"`, `"graph"`, `"membrane"`).
    pub fn view_mode_str(&self) -> &'static str {
        match self.view_mode {
            EngineViewMode::Document => "document",
            EngineViewMode::Graph => "graph",
            EngineViewMode::Membrane => "membrane",
        }
    }

    pub fn graph_is_sleeping(&self) -> bool {
        self.graph_ctrl.is_sleeping()
    }

    pub fn graph_reheat(&mut self) {
        self.graph_ctrl.wake_up();
        for _ in 0..10 {
            self.graph_ctrl.step();
        }
    }

    pub fn graph_selected_node_id(&self) -> String {
        self.graph_selected_node_id.clone().unwrap_or_default()
    }

    pub fn graph_add_node(&mut self) -> String {
        let idx = self.graph_ctrl.full_graph.all_nodes().len() + 1;
        let id = format!("conceito_{idx}.md");
        let label = format!("Conceito {idx}");
        let _ = self.graph_ctrl.add_custom_node(&id, &label, NodeType::Note);
        self.graph_selected_node_id = Some(id.clone());
        self.graph_ctrl.wake_up();
        id
    }

    pub fn graph_delete_selected(&mut self) -> bool {
        if let Some(id) = self.graph_selected_node_id.clone() {
            let ok = self.graph_ctrl.remove_node(&id);
            if ok {
                self.graph_selected_node_id = None;
                if self.graph_connecting_source.as_deref() == Some(id.as_str()) {
                    self.graph_connecting_source = None;
                }
            }
            ok
        } else {
            false
        }
    }

    pub fn graph_toggle_hide_orphans(&mut self) -> bool {
        let mut f = self.graph_ctrl.filter_config.clone();
        f.hide_orphans = !f.hide_orphans;
        let v = f.hide_orphans;
        self.graph_ctrl.update_filters(f);
        v
    }

    pub fn graph_toggle_hide_unresolved(&mut self) -> bool {
        let mut f = self.graph_ctrl.filter_config.clone();
        f.hide_unresolved = !f.hide_unresolved;
        let v = f.hide_unresolved;
        self.graph_ctrl.update_filters(f);
        v
    }

    pub fn graph_unpin_selected(&mut self) -> bool {
        if let Some(id) = self.graph_selected_node_id.clone() {
            self.graph_ctrl.unpin_node(&id)
        } else {
            false
        }
    }

    pub fn graph_start_connect(&mut self) -> bool {
        if let Some(id) = self.graph_selected_node_id.clone() {
            self.graph_connecting_source = Some(id);
            true
        } else {
            false
        }
    }

    pub fn graph_set_selected_color(&mut self, hex: &str) {
        if let Some(id) = self.graph_selected_node_id.clone() {
            self.graph_ctrl.set_node_color(&id, hex);
        }
    }

    pub fn graph_adjust_selected_radius(&mut self, delta: f32) {
        if let Some(id) = self.graph_selected_node_id.clone() {
            self.graph_ctrl.adjust_node_radius(&id, delta);
        }
    }

    pub fn graph_zoom(&mut self, delta: f32) {
        if delta > 0.0 {
            self.graph_ctrl.zoom_in();
        } else if delta < 0.0 {
            self.graph_ctrl.zoom_out();
        } else {
            self.graph_ctrl.zoom_reset();
        }
    }

    pub fn graph_save_grafo(&mut self) -> String {
        if let Some(active) = self.grimoire_mgr.active_grimoire() {
            let path = active.path.join("Grafo Conhecimento.grafo");
            if self.graph_ctrl.save_to_grafo_file(&path).is_ok() {
                self.refresh_file_tree();
                return "Grafo Conhecimento.grafo".to_string();
            }
        }
        String::new()
    }

    pub fn canvas_selected_node_id(&self) -> String {
        self.canvas_ctrl.selected_node_id.clone().unwrap_or_default()
    }

    pub fn canvas_selected_node_text(&self) -> String {
        let Some(sel) = self.canvas_ctrl.selected_node_id.as_deref() else {
            return String::new();
        };
        let (nodes, _) = self.canvas_ctrl.to_visual_models();
        nodes
            .into_iter()
            .find(|n| n.id == sel)
            .map(|n| n.content)
            .unwrap_or_default()
    }

    pub fn canvas_add_text_card(&mut self) -> String {
        let id = self.canvas_ctrl.add_text_card("Nova Ideia");
        let _ = self.canvas_ctrl.save_to_disk();
        id
    }

    pub fn canvas_add_note_card(&mut self, path: &str) -> String {
        let target = if path.is_empty() {
            self.state
                .active_note_path
                .clone()
                .unwrap_or_else(|| "Nota.md".to_string())
        } else {
            path.to_string()
        };
        let id = self.canvas_ctrl.add_file_card(&target);
        let _ = self.canvas_ctrl.save_to_disk();
        id
    }

    pub fn canvas_delete_selected(&mut self) -> bool {
        let removed = self.canvas_ctrl.delete_selected().is_some();
        if removed {
            let _ = self.canvas_ctrl.save_to_disk();
        }
        removed
    }

    pub fn canvas_update_selected_text(&mut self, new_text: &str) -> bool {
        let Some(sel) = self.canvas_ctrl.selected_node_id.clone() else {
            return false;
        };
        let ok = self.canvas_ctrl.apply_node_edit(&sel, new_text);
        if ok {
            let _ = self.canvas_ctrl.save_to_disk();
        }
        ok
    }

    pub fn canvas_start_connect(&mut self) -> bool {
        if let Some(id) = self.canvas_ctrl.selected_node_id.clone() {
            self.canvas_connecting_source = Some(id);
            true
        } else {
            false
        }
    }

    pub fn canvas_zoom(&mut self, delta: f32) {
        if delta > 0.0 {
            self.canvas_ctrl.zoom_in();
        } else if delta < 0.0 {
            self.canvas_ctrl.zoom_out();
        } else {
            self.canvas_ctrl.zoom_reset();
        }
    }

    pub fn canvas_fit_all(&mut self) {
        self.canvas_ctrl
            .fit_all(self.last_viewport_w.max(200.0), self.last_viewport_h.max(200.0));
    }

    // ==================== QUICK SWITCHER & PALETA DE COMANDOS ====================

    pub fn quick_open(&mut self, mode: &str) {
        let m = if mode.trim().eq_ignore_ascii_case("commands") {
            QuickMode::Commands
        } else {
            QuickMode::Files
        };
        for entry in &self.state.entries {
            if !entry.is_folder {
                self.quick_mgr.register_note(&entry.path, &entry.name);
            }
        }
        self.quick_mgr.open(m);
    }

    pub fn quick_close(&mut self) {
        self.quick_mgr.close();
    }

    pub fn quick_is_open(&self) -> bool {
        self.quick_mgr.is_open
    }

    pub fn quick_mode_str(&self) -> &'static str {
        match self.quick_mgr.mode {
            QuickMode::Files => "files",
            QuickMode::Commands => "commands",
        }
    }

    pub fn quick_set_query(&mut self, query: &str) {
        self.quick_mgr.set_query(query);
    }

    pub fn quick_select_next(&mut self) {
        self.quick_mgr.select_next();
    }

    pub fn quick_select_prev(&mut self) {
        self.quick_mgr.select_prev();
    }

    pub fn quick_items(&self) -> Vec<EngineQuickItemDto> {
        self.quick_mgr
            .filtered_items
            .iter()
            .enumerate()
            .take(18)
            .map(|(i, item)| EngineQuickItemDto {
                id: item.id.clone(),
                title: item.title.clone(),
                subtitle: item.subtitle.clone(),
                icon: item.item_type.icon().to_string(),
                action_id: item.action_id.clone(),
                is_selected: i == self.quick_mgr.selected_index,
            })
            .collect()
    }

    pub fn quick_execute_selected(&mut self) -> String {
        let selected_id = self
            .quick_mgr
            .selected_item()
            .map(|it| it.id.clone())
            .unwrap_or_default();
        if selected_id.is_empty() {
            return String::new();
        }
        self.quick_execute_item(&selected_id)
    }

    pub fn quick_execute_item(&mut self, id: &str) -> String {
        let found = self
            .quick_mgr
            .filtered_items
            .iter()
            .find(|it| it.id == id)
            .cloned();
        let Some(item) = found else {
            return String::new();
        };
        self.quick_mgr.close();
        if item.action_id == "open_note" {
            self.open_note_tab(&item.id);
            return "open_note".to_string();
        }
        let act = item.action_id.as_str();
        match act {
            "toggle_sidebar" => {
                self.toggle_sidebar();
            }
            "cycle_theme" => {
                self.cycle_theme();
            }
            "toggle_editor_mode" | "toggle_source_mode" => {
                self.toggle_editor_mode();
            }
            "new_note" | "create_new_note" => {
                self.create_new_note("");
            }
            "new_membrane" | "create_new_membrane" => {
                self.create_new_membrane("");
            }
            "open_graph" | "toggle_graph" => {
                if self.view_mode == EngineViewMode::Graph {
                    self.set_view_mode("document");
                } else {
                    self.set_view_mode("graph");
                }
            }
            "open_settings" => {
                self.settings_open();
            }
            "open_sync" => {
                self.sync_open();
            }
            "open_stickers" => {
                self.sticker_modal_open();
            }
            "open_grimoires" => {
                self.grimoire_modal_open();
            }
            "split_view" | "toggle_split_view" => {
                self.toggle_split_view();
            }
            _ => {
                self.dispatch_rml_action("quick", act, &item.id);
            }
        }
        item.action_id
    }

    // ==================== CONFIGURAÇÕES (SETTINGS) ====================

    pub fn settings_open(&mut self) {
        self.settings_ctrl.open();
    }

    pub fn settings_close(&mut self) {
        self.settings_ctrl.close();
    }

    pub fn settings_toggle(&mut self) {
        self.settings_ctrl.toggle();
    }

    pub fn settings_is_open(&self) -> bool {
        self.settings_ctrl.is_open()
    }

    pub fn settings_active_tab(&self) -> i32 {
        self.settings_ctrl.active_tab_index()
    }

    pub fn settings_select_tab(&mut self, index: i32) {
        self.settings_ctrl.select_tab_by_index(index);
    }

    pub fn settings_snapshot(&self) -> EngineSettingsDto {
        let s = self.settings_ctrl.settings();
        EngineSettingsDto {
            font_size: s.font_size,
            tab_size: s.tab_size,
            line_wrapping: s.line_wrapping,
            default_live_preview: s.default_live_preview,
            compact_mode: s.compact_mode,
            confirm_before_delete: self.confirm_before_delete(),
            renderer_mode: self.renderer_preference().to_string(),
            theme_name: self.active_theme_name().to_string(),
            version: s.version.clone(),
        }
    }

    pub fn settings_adjust_font_size(&mut self, delta: i32) -> u32 {
        let cur = self.settings_ctrl.settings().font_size as i32;
        let next = (cur + delta).clamp(10, 32) as u32;
        self.settings_ctrl.settings_mut().set_font_size(next);
        next
    }

    pub fn settings_adjust_tab_size(&mut self, delta: i32) -> u32 {
        let cur = self.settings_ctrl.settings().tab_size as i32;
        let next = (cur + delta).clamp(2, 8) as u32;
        self.settings_ctrl.settings_mut().set_tab_size(next);
        next
    }

    pub fn settings_toggle_line_wrapping(&mut self) -> bool {
        let v = !self.settings_ctrl.settings().line_wrapping;
        self.settings_ctrl.settings_mut().line_wrapping = v;
        v
    }

    pub fn settings_toggle_live_preview(&mut self) -> bool {
        let v = !self.settings_ctrl.settings().default_live_preview;
        self.settings_ctrl.settings_mut().default_live_preview = v;
        v
    }

    pub fn settings_toggle_compact_mode(&mut self) -> bool {
        let v = !self.settings_ctrl.settings().compact_mode;
        self.settings_ctrl.settings_mut().compact_mode = v;
        v
    }

    // ==================== GRIMÓRIOS ====================

    pub fn grimoire_modal_open(&mut self) {
        self.grimoire_mgr.open_modal();
    }

    pub fn grimoire_modal_close(&mut self) {
        self.grimoire_mgr.close_modal();
    }

    pub fn grimoire_modal_is_open(&self) -> bool {
        self.grimoire_mgr.is_modal_open()
    }

    pub fn list_grimoires(&self) -> Vec<EngineGrimoireDto> {
        let active_path = self
            .grimoire_mgr
            .active_grimoire()
            .map(|g| g.path.clone());
        self.grimoire_mgr
            .known_grimoires()
            .iter()
            .map(|g| EngineGrimoireDto {
                name: g.name.clone(),
                path: g.path.to_string_lossy().to_string(),
                is_active: active_path.as_ref() == Some(&g.path),
            })
            .collect()
    }

    pub fn switch_grimoire(&mut self, path: &str) -> bool {
        let p = std::path::Path::new(path);
        if self.grimoire_mgr.open_existing_grimoire(p).is_err() {
            return false;
        }
        if let Some(active) = self.grimoire_mgr.active_grimoire() {
            self.state.vault_name = active.name.clone();
            self.state.vault_path = active.path.to_string_lossy().to_string();
        }
        self.refresh_file_tree();
        if let Some(first_file) = self.state.entries.iter().find(|e| !e.is_folder).cloned() {
            self.open_note_tab(&first_file.path);
        }
        self.grimoire_mgr.close_modal();
        true
    }

    pub fn create_grimoire_in_default(&mut self, name: &str) -> String {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return "Nome do Grimório vazio".to_string();
        }
        let parent_dir = self
            .grimoire_mgr
            .active_grimoire()
            .and_then(|g| g.path.parent().map(|p| p.to_path_buf()))
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.eq_ignore_ascii_case("grimories") || n.eq_ignore_ascii_case("Vaults"))
                    .unwrap_or(false)
            })
            .unwrap_or_else(|| std::path::PathBuf::from("grimories"));
        match self.grimoire_mgr.create_grimoire(&parent_dir, trimmed) {
            Ok(info) => {
                let path_str = info.path.to_string_lossy().to_string();
                let _ = self.switch_grimoire(&path_str);
                String::new()
            }
            Err(e) => e,
        }
    }

    // ==================== STICKERS ====================

    pub fn sticker_modal_open(&mut self) {
        self.sticker_modal_open = true;
    }

    pub fn sticker_modal_close(&mut self) {
        self.sticker_modal_open = false;
    }

    pub fn sticker_modal_is_open(&self) -> bool {
        self.sticker_modal_open
    }

    pub fn sticker_categories(&self) -> Vec<String> {
        self.sticker_ctrl
            .categories()
            .into_iter()
            .map(String::from)
            .collect()
    }

    pub fn sticker_search(&self, query: &str, category: &str) -> Vec<EngineStickerDto> {
        let items = if category.trim().is_empty() || category.eq_ignore_ascii_case("Todas") {
            self.sticker_ctrl.search(query)
        } else {
            self.sticker_ctrl.search_in_category(query, category)
        };
        items
            .into_iter()
            .map(|s| EngineStickerDto {
                id: s.id,
                name: s.name,
                category: s.category,
                glyph: s.icon,
            })
            .collect()
    }

    pub fn sticker_insert(&mut self, glyph: &str) -> bool {
        if glyph.is_empty() {
            return false;
        }
        self.doc_editor.insert_text(glyph);
        self.sync_active_note_after_edit();
        self.sticker_modal_open = false;
        true
    }

    // ==================== SYNC P2P & QR CODE ====================

    pub fn sync_open(&mut self) {
        self.sync_ctrl.open();
        if self.sync_ctrl.current_room_code.is_none() {
            self.sync_ctrl.generate_room_code();
        }
    }

    pub fn sync_close(&mut self) {
        self.sync_ctrl.close();
    }

    pub fn sync_is_open(&self) -> bool {
        self.sync_ctrl.is_open
    }

    pub fn sync_generate_room(&mut self) -> String {
        self.sync_ctrl.generate_room_code()
    }

    pub fn sync_join_room(&mut self, code: &str, user_name: &str) -> String {
        let user = if user_name.trim().is_empty() {
            "Você"
        } else {
            user_name.trim()
        };
        match self.sync_ctrl.join_room(code, user) {
            Ok(msg) => msg,
            Err(err) => err,
        }
    }

    pub fn sync_leave_room(&mut self) {
        self.sync_ctrl.leave_room();
    }

    pub fn sync_status_info(&self) -> EngineSyncStatusDto {
        EngineSyncStatusDto {
            room_code: self
                .sync_ctrl
                .current_room_code
                .clone()
                .unwrap_or_default(),
            is_connected: self.sync_ctrl.is_connected,
            status_message: self.sync_ctrl.status_message.clone(),
            peer_count: self.sync_ctrl.peers.len(),
        }
    }

    fn render_qr_viewport(&self, width: u32, height: u32, out_rgba: &mut Vec<u8>) -> bool {
        let len = (width as usize).saturating_mul(height as usize).saturating_mul(4);
        out_rgba.resize(len, 255);
        for px in out_rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&[245, 245, 250, 255]);
        }
        let Some((qw, qh, qrgba)) = self.sync_ctrl.create_qr_rgba8() else {
            return true;
        };
        if qw == 0 || qh == 0 {
            return true;
        }
        let pad = 8u32;
        let avail_w = width.saturating_sub(pad * 2).max(1);
        let avail_h = height.saturating_sub(pad * 2).max(1);
        let side = avail_w.min(avail_h);
        let ox = (width - side) / 2;
        let oy = (height - side) / 2;
        for dy in 0..side {
            let sy = (dy * qh) / side;
            for dx in 0..side {
                let sx = (dx * qw) / side;
                let sidx = ((sy * qw + sx) as usize) * 4;
                let didx = (((oy + dy) * width + (ox + dx)) as usize) * 4;
                if sidx + 3 < qrgba.len() && didx + 3 < out_rgba.len() {
                    out_rgba[didx..didx + 4].copy_from_slice(&qrgba[sidx..sidx + 4]);
                }
            }
        }
        true
    }

    // ==================== GESTOS TOUCH (MOBILE) ====================

    pub fn send_touch_event(&mut self, kind: u8, finger_id: u64, x: f32, y: f32) -> bool {
        match kind {
            0 => {
                self.touch_tracker.touch_down(finger_id, x, y);
                true
            }
            1 => {
                let action = self.touch_tracker.touch_move(finger_id, x, y);
                match action {
                    TouchAction::Pan(dx, dy) => {
                        match self.view_mode {
                            EngineViewMode::Document => {
                                self.doc_editor.scroll_by(-dy);
                            }
                            EngineViewMode::Graph => {
                                self.graph_ctrl.handle_pointer_move(dx, dy);
                            }
                            EngineViewMode::Membrane => {
                                self.canvas_ctrl.handle_pointer_move(dx, dy);
                            }
                        }
                        true
                    }
                    TouchAction::Pinch { scale_factor, .. } => {
                        if (scale_factor - 1.0).abs() > 0.02 {
                            match self.view_mode {
                                EngineViewMode::Graph => {
                                    if scale_factor > 1.0 {
                                        self.graph_ctrl.zoom_in();
                                    } else {
                                        self.graph_ctrl.zoom_out();
                                    }
                                }
                                EngineViewMode::Membrane => {
                                    if scale_factor > 1.0 {
                                        self.canvas_ctrl.zoom_in();
                                    } else {
                                        self.canvas_ctrl.zoom_out();
                                    }
                                }
                                EngineViewMode::Document => {}
                            }
                            true
                        } else {
                            false
                        }
                    }
                    TouchAction::None => false,
                }
            }
            2 => {
                self.touch_tracker.touch_up(finger_id);
                true
            }
            _ => false,
        }
    }

    /// Alterna entre Live Preview (`Reading`) e Fonte Bruta (`Edit`) (`Ctrl+E`).
    pub fn toggle_editor_mode(&mut self) -> String {
        self.editor_ctrl.mode = self.editor_ctrl.mode.toggle();
        self.doc_editor.source_mode = self.editor_ctrl.mode.is_source_mode();
        self.editor_ctrl.mode.label().to_string()
    }

    /// Retorna o rótulo do modo atual do editor.
    pub fn editor_mode_label(&self) -> &'static str {
        self.editor_ctrl.mode.label()
    }

    /// Retorna `true` se o editor estiver em modo Fonte Bruta.
    pub fn is_source_mode(&self) -> bool {
        self.doc_editor.source_mode
    }

    /// Sincroniza métricas e persiste o conteúdo do `DocumentEditor` no Grimório ativo.
    fn sync_active_note_after_edit(&mut self) {
        let content = self.doc_editor.text();
        self.state.active_note_content = content.clone();
        if let Some(active_path) = self.state.active_note_path.clone() {
            if self.grimoire_mgr.active_grimoire().is_some() {
                let _ = self.grimoire_mgr.write_entry_text(&active_path, &content);
            }
        }
    }

    /// Insere texto UTF-8 (via `SDL_EVENT_TEXT_INPUT` ou `Ctrl+V`) no `DocumentEditor`.
    pub fn send_viewport_text(&mut self, _tab_id: &str, text: &str) -> bool {
        if text.is_empty() {
            return false;
        }
        self.doc_editor.insert_text(text);
        self.sync_active_note_after_edit();
        true
    }

    /// Consome texto copiado/recortado pendente para envio ao clipboard do sistema operacional.
    pub fn take_clipboard_out(&mut self) -> String {
        self.pending_clipboard_out.take().unwrap_or_default()
    }

    /// Despacha eventos normalizados de mouse/teclado/scroll do `CustomViewport` para o Rust.
    pub fn send_viewport_input(&mut self, _tab_id: &str, input: EngineViewportInput) -> bool {
        let shift = (input.modifiers & 1) != 0;
        let ctrl = (input.modifiers & 2) != 0;
        let alt = (input.modifiers & 4) != 0;

        match self.view_mode {
            EngineViewMode::Graph => match input.kind {
                1 => {
                    self.last_mouse_x = input.x;
                    self.last_mouse_y = input.y;
                    let hit = self.graph_ctrl.handle_pointer_down(
                        input.x,
                        input.y,
                        self.last_viewport_w.max(100.0),
                        self.last_viewport_h.max(100.0),
                    );
                    self.graph_selected_node_id = hit.clone();
                    if let (Some(src), Some(dst)) = (self.graph_connecting_source.take(), hit.as_ref()) {
                        if src != *dst {
                            let _ = self.graph_ctrl.connect_nodes(&src, dst);
                            self.graph_ctrl.wake_up();
                        }
                    }
                    true
                }
                0 => {
                    let dx = input.x - self.last_mouse_x;
                    let dy = input.y - self.last_mouse_y;
                    self.last_mouse_x = input.x;
                    self.last_mouse_y = input.y;
                    self.graph_ctrl.handle_pointer_move(dx, dy);
                    true
                }
                2 => {
                    let _ = self.graph_ctrl.handle_pointer_up();
                    true
                }
                3 => {
                    if input.dy > 0.0 {
                        self.graph_ctrl.zoom_in();
                    } else if input.dy < 0.0 {
                        self.graph_ctrl.zoom_out();
                    }
                    true
                }
                _ => false,
            },
            EngineViewMode::Membrane => match input.kind {
                1 => {
                    self.last_mouse_x = input.x;
                    self.last_mouse_y = input.y;
                    let hit = self.canvas_ctrl.handle_pointer_down(input.x, input.y);
                    if let (Some(src), Some(dst)) = (self.canvas_connecting_source.take(), hit.as_ref()) {
                        if src != *dst {
                            let _ = self.canvas_ctrl.connect_cards(&src, dst);
                            let _ = self.canvas_ctrl.save_to_disk();
                        }
                    }
                    true
                }
                0 => {
                    let dx = input.x - self.last_mouse_x;
                    let dy = input.y - self.last_mouse_y;
                    self.last_mouse_x = input.x;
                    self.last_mouse_y = input.y;
                    self.canvas_ctrl.handle_pointer_move(dx, dy);
                    true
                }
                2 => {
                    let _ = self.canvas_ctrl.handle_pointer_up();
                    let _ = self.canvas_ctrl.save_to_disk();
                    true
                }
                3 => {
                    if input.dy > 0.0 {
                        self.canvas_ctrl.zoom_in();
                    } else if input.dy < 0.0 {
                        self.canvas_ctrl.zoom_out();
                    }
                    true
                }
                _ => false,
            },
            EngineViewMode::Document => match input.kind {
                0 => {
                    self.doc_editor.handle_pointer_move(input.x, input.y);
                    true
                }
                1 => {
                    self.doc_editor.handle_pointer_down(input.x, input.y, shift);
                    true
                }
                3 => {
                    self.doc_editor.scroll_by(input.dy * 28.0);
                    true
                }
                4 => {
                    let key_str = match input.button_or_key {
                        8 => "\u{8}".to_string(),
                        9 => "\t".to_string(),
                        13 => "\n".to_string(),
                        127 => "\u{7f}".to_string(),
                        0xF700..=0xF72B => {
                            char::from_u32(input.button_or_key).map(|c| c.to_string()).unwrap_or_default()
                        }
                        other => char::from_u32(other).map(|c| c.to_string()).unwrap_or_default(),
                    };
                    if key_str.is_empty() {
                        return false;
                    }
                    match self.doc_editor.handle_key_event(&key_str, ctrl, shift, alt) {
                        DocumentKeyOutcome::Modified => {
                            self.sync_active_note_after_edit();
                            true
                        }
                        DocumentKeyOutcome::CursorMoved => true,
                        DocumentKeyOutcome::Copy(s) => {
                            self.pending_clipboard_out = Some(s);
                            true
                        }
                        DocumentKeyOutcome::Cut(s) => {
                            self.pending_clipboard_out = Some(s);
                            self.sync_active_note_after_edit();
                            true
                        }
                        DocumentKeyOutcome::PasteRequested | DocumentKeyOutcome::Ignored => false,
                    }
                }
                _ => false,
            },
        }
    }

    /// Despacha ações vindas de templates RML ou plugins declarativos.
    pub fn dispatch_rml_action(&mut self, plugin_id: &str, action_id: &str, payload: &str) {
        self.last_action_log = format!("{plugin_id}:{action_id}:{payload}");
        match action_id {
            "cycle_theme" => {
                let _ = self.cycle_theme();
            }
            "toggle_sidebar" => {
                self.state.toggle_sidebar();
            }
            "open_note" if !payload.is_empty() => {
                let _ = self.open_note_tab(payload);
            }
            _ => {}
        }
    }
}

fn theme_to_canvas_palette(t: &ThemeColors) -> CanvasPalette {
    CanvasPalette {
        background: parse_hex_rgba(&t.background, 255),
        surface: parse_hex_rgba(&t.surface, 255),
        border: parse_hex_rgba(&t.border, 255),
        text_primary: parse_hex_rgba(&t.text_primary, 255),
        text_secondary: parse_hex_rgba(&t.text_secondary, 255),
        accent: parse_hex_rgba(&t.accent, 255),
        grid: parse_hex_rgba(&t.border, 150),
    }
}

fn theme_to_document_colors(t: &ThemeColors) -> DocumentThemeColors {
    DocumentThemeColors {
        background: parse_hex_rgba(&t.background, 255),
        text_primary: parse_hex_rgba(&t.text_primary, 255),
        text_muted: parse_hex_rgba(&t.text_muted, 255),
        accent: parse_hex_rgba(&t.accent, 255),
        selection: parse_hex_rgba(&t.accent, 80),
        surface: parse_hex_rgba(&t.surface, 255),
    }
}

fn parse_hex_rgba(hex: &str, alpha: u8) -> [u8; 4] {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_engine_lifecycle_tabs_theme_and_software_render() {
        let mut engine = GnosisEngine::new("");
        assert!(!engine.vault_name().is_empty());

        let tabs_before = engine.list_tabs();
        assert!(!tabs_before.is_empty());

        let opened = engine.open_note_tab("02_Estudos/Grafos e Física 2D.md");
        assert_eq!(opened.kind, EngineTabKind::Document);
        assert!(opened.is_active);

        let rcss = engine.active_theme_rcss();
        assert!(rcss.contains("background-color:"));
        assert!(rcss.contains("Abyss"));

        let next_theme = engine.cycle_theme();
        assert_eq!(next_theme, "Aether");

        let mut rgba = Vec::new();
        let ok = engine.render_software_viewport(&opened.id, 640, 360, 0.016, &mut rgba);
        assert!(ok);
        assert_eq!(rgba.len(), 640 * 360 * 4);

        engine.dispatch_rml_action("core", "toggle_sidebar", "");
        assert!(engine.last_action_log.contains("toggle_sidebar"));
    }

    #[test]
    fn test_modals_qr_and_touch_gestures() {
        let mut engine = GnosisEngine::new("");

        // Quick Switcher (Ctrl+O / Ctrl+P)
        engine.quick_open("files");
        assert!(engine.quick_is_open());
        assert_eq!(engine.quick_mode_str(), "files");
        engine.quick_set_query("Gnosis");
        assert!(!engine.quick_items().is_empty());
        engine.quick_open("commands");
        assert_eq!(engine.quick_mode_str(), "commands");
        let cmd_res = engine.quick_execute_selected();
        assert!(!cmd_res.is_empty());
        engine.quick_close();
        assert!(!engine.quick_is_open());

        // Settings (Ctrl+,)
        engine.settings_open();
        assert!(engine.settings_is_open());
        let f1 = engine.settings_adjust_font_size(2);
        assert_eq!(f1, 17);
        engine.settings_select_tab(2);
        assert_eq!(engine.settings_active_tab(), 2);
        engine.settings_close();
        assert!(!engine.settings_is_open());

        // Stickers (Ctrl+Shift+E)
        engine.sticker_modal_open();
        assert!(engine.sticker_modal_is_open());
        let stickers = engine.sticker_search("", "");
        assert!(!stickers.is_empty());
        assert!(engine.sticker_insert(&stickers[0].glyph));
        assert!(!engine.sticker_modal_is_open());

        // Sync P2P + QR RGBA8
        engine.sync_open();
        assert!(engine.sync_is_open());
        let code = engine.sync_generate_room();
        assert!(!code.is_empty());
        let mut qr_rgba = Vec::new();
        assert!(engine.render_software_viewport("__qr__", 160, 160, 0.016, &mut qr_rgba));
        assert_eq!(qr_rgba.len(), 160 * 160 * 4);
        engine.sync_close();

        // Touch gestures
        assert!(engine.send_touch_event(0, 1, 100.0, 100.0));
        assert!(engine.send_touch_event(1, 1, 120.0, 110.0));
        assert!(engine.send_touch_event(2, 1, 120.0, 110.0));
    }
}
