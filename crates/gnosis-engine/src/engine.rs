//! Orquestrador headless unificado (`GnosisEngine`) em 100% Safe Rust.
//!
//! Centraliza o ciclo de vida de Grimórios, abas, editor contínuo (`DocumentEditor`),
//! grafo 2D, membrana (`.canvas`/`.membrana`), temas dinâmicos, configurações,
//! busca rápida e sincronização P2P, sem nenhuma dependência de toolkit visual.

use crate::canvas_view::CanvasViewController;
use crate::document_editor::{DocumentEditor, DocumentKeyOutcome, DocumentThemeColors};
use crate::editor::EditorController;
use crate::graph_view::GraphViewController;
use crate::grimoire::GrimoireManager;
use crate::quick_switcher::QuickSwitcherManager;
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
            canvas_ctrl: CanvasViewController::new(gnosis_core::CanvasData::default()),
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
            let content = self
                .grimoire_mgr
                .read_entry_text(path)
                .unwrap_or_else(|_| format!("# {clean_name}\n\n"));
            self.state.select_note(path, &content);
            self.doc_editor.set_text(&content);
            self.editor_ctrl = EditorController::new(path, &content);
        } else {
            self.state.select_note(path, "");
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

        let empty_canvas = "{\n  \"nodes\": [],\n  \"edges\": []\n}\n";
        if self.grimoire_mgr.active_grimoire().is_some() {
            let _ = self
                .grimoire_mgr
                .create_membrane_in_active(&candidate, empty_canvas);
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
        _tab_id: &str,
        width: u32,
        height: u32,
        _dt_secs: f32,
        out_rgba: &mut Vec<u8>,
    ) -> bool {
        if width == 0 || height == 0 {
            return false;
        }
        self.doc_editor.set_viewport(width as f32, height as f32);
        let theme = theme_to_document_colors(self.theme_mgr.active_theme());
        let (rw, rh) = self.doc_editor.render_to_rgba8(theme, out_rgba);
        rw > 0 && rh > 0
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

        match input.kind {
            0 => {
                // Move
                self.doc_editor.handle_pointer_move(input.x, input.y);
                true
            }
            1 => {
                // Down
                self.doc_editor.handle_pointer_down(input.x, input.y, shift);
                true
            }
            3 => {
                // Scroll
                self.doc_editor.scroll_by(input.dy * 28.0);
                true
            }
            4 => {
                // KeyDown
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
}
