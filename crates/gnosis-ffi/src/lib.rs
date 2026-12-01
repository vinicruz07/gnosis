//! Gnosis FFI: Fronteira segura `cxx` entre o Core em Safe Rust (`gnosis-engine`)
//! e a camada de interface gráfica em C++ (`SDL3` + `RmlUi`).

#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]

use gnosis_engine::{
    EngineTabDescriptor, EngineTabKind, EngineViewportInput, GnosisEngine,
};

#[cxx::bridge(namespace = "gnosis")]
mod ffi {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum TabKind {
        Document,
        Graph,
        Membrane,
        PluginRml,
        PluginViewport,
    }

    #[derive(Debug, Clone)]
    struct TabDescriptor {
        id: String,
        title: String,
        path: String,
        icon: String,
        kind: TabKind,
        is_active: bool,
        is_dirty: bool,
        payload_id: String,
    }

    #[derive(Debug, Clone)]
    struct TreeItemDto {
        id: String,
        name: String,
        path: String,
        is_folder: bool,
        is_expanded: bool,
        indent_level: i32,
        is_active: bool,
        icon: String,
    }

    #[derive(Debug, Clone)]
    struct QuickItemDto {
        id: String,
        title: String,
        subtitle: String,
        icon: String,
        action_id: String,
        is_selected: bool,
    }

    #[derive(Debug, Clone)]
    struct SettingsDto {
        font_size: u32,
        tab_size: u32,
        line_wrapping: bool,
        default_live_preview: bool,
        compact_mode: bool,
        confirm_before_delete: bool,
        renderer_mode: String,
        theme_name: String,
        version: String,
    }

    #[derive(Debug, Clone)]
    struct GrimoireDto {
        name: String,
        path: String,
        is_active: bool,
    }

    #[derive(Debug, Clone)]
    struct StickerDto {
        id: String,
        name: String,
        category: String,
        glyph: String,
    }

    #[derive(Debug, Clone)]
    struct SyncStatusDto {
        room_code: String,
        is_connected: bool,
        status_message: String,
        peer_count: usize,
    }

    #[derive(Debug, Clone, Copy)]
    struct ViewportInput {
        kind: u8,
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
        button_or_key: u32,
        modifiers: u8,
    }

    extern "Rust" {
        type GnosisHost;

        fn create_engine(grimoire_hint: &str) -> Box<GnosisHost>;

        fn list_tabs(self: &GnosisHost) -> Vec<TabDescriptor>;
        fn open_note_tab(self: &mut GnosisHost, path: &str) -> TabDescriptor;
        fn select_tab(self: &mut GnosisHost, tab_id: &str);
        fn close_tab(self: &mut GnosisHost, tab_id: &str);
        fn go_back(self: &mut GnosisHost) -> bool;
        fn go_forward(self: &mut GnosisHost) -> bool;
        fn can_go_back(self: &GnosisHost) -> bool;
        fn can_go_forward(self: &GnosisHost) -> bool;
        fn toggle_split_view(self: &mut GnosisHost) -> bool;
        fn is_split_view(self: &GnosisHost) -> bool;

        fn toggle_sidebar(self: &mut GnosisHost) -> bool;
        fn is_sidebar_open(self: &GnosisHost) -> bool;
        fn toggle_folder(self: &mut GnosisHost, path: &str);
        fn create_new_note(self: &mut GnosisHost, folder_prefix: &str) -> TabDescriptor;
        fn create_new_folder(self: &mut GnosisHost, parent_prefix: &str) -> bool;
        fn create_new_membrane(self: &mut GnosisHost, folder_prefix: &str) -> TabDescriptor;
        fn delete_entry(self: &mut GnosisHost, path: &str) -> bool;
        fn confirm_before_delete(self: &GnosisHost) -> bool;
        fn set_confirm_before_delete(self: &mut GnosisHost, confirm: bool);

        fn visible_tree_items(self: &GnosisHost) -> Vec<TreeItemDto>;
        fn vault_name(self: &GnosisHost) -> String;
        fn word_count(self: &GnosisHost) -> usize;
        fn char_count(self: &GnosisHost) -> usize;

        fn cycle_theme(self: &mut GnosisHost) -> String;
        fn active_theme_name(self: &GnosisHost) -> String;
        fn active_theme_rcss(self: &GnosisHost) -> String;

        fn renderer_preference(self: &GnosisHost) -> String;
        fn set_renderer_preference(self: &mut GnosisHost, mode: &str) -> String;

        fn render_software_viewport(
            self: &mut GnosisHost,
            tab_id: &str,
            width: u32,
            height: u32,
            dt_secs: f32,
            out_rgba: &mut Vec<u8>,
        ) -> bool;

        fn toggle_editor_mode(self: &mut GnosisHost) -> String;
        fn editor_mode_label(self: &GnosisHost) -> String;
        fn is_source_mode(self: &GnosisHost) -> bool;
        fn send_viewport_text(self: &mut GnosisHost, tab_id: &str, text: &str) -> bool;
        fn take_clipboard_out(self: &mut GnosisHost) -> String;

        fn set_view_mode(self: &mut GnosisHost, mode: &str) -> String;
        fn view_mode_str(self: &GnosisHost) -> String;

        fn graph_is_sleeping(self: &GnosisHost) -> bool;
        fn graph_reheat(self: &mut GnosisHost);
        fn graph_selected_node_id(self: &GnosisHost) -> String;
        fn graph_add_node(self: &mut GnosisHost) -> String;
        fn graph_delete_selected(self: &mut GnosisHost) -> bool;
        fn graph_toggle_hide_orphans(self: &mut GnosisHost) -> bool;
        fn graph_toggle_hide_unresolved(self: &mut GnosisHost) -> bool;
        fn graph_unpin_selected(self: &mut GnosisHost) -> bool;
        fn graph_start_connect(self: &mut GnosisHost) -> bool;
        fn graph_set_selected_color(self: &mut GnosisHost, hex: &str);
        fn graph_adjust_selected_radius(self: &mut GnosisHost, delta: f32);
        fn graph_zoom(self: &mut GnosisHost, delta: f32);
        fn graph_save_grafo(self: &mut GnosisHost) -> String;

        fn canvas_selected_node_id(self: &GnosisHost) -> String;
        fn canvas_selected_node_text(self: &GnosisHost) -> String;
        fn canvas_add_text_card(self: &mut GnosisHost) -> String;
        fn canvas_add_note_card(self: &mut GnosisHost, path: &str) -> String;
        fn canvas_delete_selected(self: &mut GnosisHost) -> bool;
        fn canvas_update_selected_text(self: &mut GnosisHost, new_text: &str) -> bool;
        fn canvas_start_connect(self: &mut GnosisHost) -> bool;
        fn canvas_zoom(self: &mut GnosisHost, delta: f32);
        fn canvas_fit_all(self: &mut GnosisHost);

        fn quick_open(self: &mut GnosisHost, mode: &str);
        fn quick_close(self: &mut GnosisHost);
        fn quick_is_open(self: &GnosisHost) -> bool;
        fn quick_mode_str(self: &GnosisHost) -> String;
        fn quick_set_query(self: &mut GnosisHost, query: &str);
        fn quick_select_next(self: &mut GnosisHost);
        fn quick_select_prev(self: &mut GnosisHost);
        fn quick_items(self: &GnosisHost) -> Vec<QuickItemDto>;
        fn quick_execute_selected(self: &mut GnosisHost) -> String;
        fn quick_execute_item(self: &mut GnosisHost, id: &str) -> String;

        fn settings_open(self: &mut GnosisHost);
        fn settings_close(self: &mut GnosisHost);
        fn settings_toggle(self: &mut GnosisHost);
        fn settings_is_open(self: &GnosisHost) -> bool;
        fn settings_active_tab(self: &GnosisHost) -> i32;
        fn settings_select_tab(self: &mut GnosisHost, index: i32);
        fn settings_snapshot(self: &GnosisHost) -> SettingsDto;
        fn settings_adjust_font_size(self: &mut GnosisHost, delta: i32) -> u32;
        fn settings_adjust_tab_size(self: &mut GnosisHost, delta: i32) -> u32;
        fn settings_toggle_line_wrapping(self: &mut GnosisHost) -> bool;
        fn settings_toggle_live_preview(self: &mut GnosisHost) -> bool;
        fn settings_toggle_compact_mode(self: &mut GnosisHost) -> bool;

        fn grimoire_modal_open(self: &mut GnosisHost);
        fn grimoire_modal_close(self: &mut GnosisHost);
        fn grimoire_modal_is_open(self: &GnosisHost) -> bool;
        fn list_grimoires(self: &GnosisHost) -> Vec<GrimoireDto>;
        fn switch_grimoire(self: &mut GnosisHost, path: &str) -> bool;
        fn create_grimoire_in_default(self: &mut GnosisHost, name: &str) -> String;

        fn sticker_modal_open(self: &mut GnosisHost);
        fn sticker_modal_close(self: &mut GnosisHost);
        fn sticker_modal_is_open(self: &GnosisHost) -> bool;
        fn sticker_categories(self: &GnosisHost) -> Vec<String>;
        fn sticker_search(self: &GnosisHost, query: &str, category: &str) -> Vec<StickerDto>;
        fn sticker_insert(self: &mut GnosisHost, glyph: &str) -> bool;

        fn sync_open(self: &mut GnosisHost);
        fn sync_close(self: &mut GnosisHost);
        fn sync_is_open(self: &GnosisHost) -> bool;
        fn sync_generate_room(self: &mut GnosisHost) -> String;
        fn sync_join_room(self: &mut GnosisHost, code: &str, user_name: &str) -> String;
        fn sync_leave_room(self: &mut GnosisHost);
        fn sync_status_info(self: &GnosisHost) -> SyncStatusDto;

        fn send_touch_event(
            self: &mut GnosisHost,
            kind: u8,
            finger_id: u64,
            x: f32,
            y: f32,
        ) -> bool;

        fn send_viewport_input(
            self: &mut GnosisHost,
            tab_id: &str,
            input: ViewportInput,
        ) -> bool;

        fn dispatch_rml_action(
            self: &mut GnosisHost,
            plugin_id: &str,
            action_id: &str,
            payload: &str,
        );
    }
}

pub struct GnosisHost {
    inner: GnosisEngine,
}

fn map_tab_kind(kind: EngineTabKind) -> ffi::TabKind {
    match kind {
        EngineTabKind::Document => ffi::TabKind::Document,
        EngineTabKind::Graph => ffi::TabKind::Graph,
        EngineTabKind::Membrane => ffi::TabKind::Membrane,
        EngineTabKind::PluginRml => ffi::TabKind::PluginRml,
        EngineTabKind::PluginViewport => ffi::TabKind::PluginViewport,
    }
}

fn map_tab(t: EngineTabDescriptor) -> ffi::TabDescriptor {
    ffi::TabDescriptor {
        id: t.id,
        title: t.title,
        path: t.path,
        icon: t.icon,
        kind: map_tab_kind(t.kind),
        is_active: t.is_active,
        is_dirty: t.is_dirty,
        payload_id: t.payload_id,
    }
}

pub fn create_engine(grimoire_hint: &str) -> Box<GnosisHost> {
    Box::new(GnosisHost {
        inner: GnosisEngine::new(grimoire_hint),
    })
}

impl GnosisHost {
    pub fn list_tabs(&self) -> Vec<ffi::TabDescriptor> {
        self.inner.list_tabs().into_iter().map(map_tab).collect()
    }

    pub fn open_note_tab(&mut self, path: &str) -> ffi::TabDescriptor {
        map_tab(self.inner.open_note_tab(path))
    }

    pub fn select_tab(&mut self, tab_id: &str) {
        self.inner.select_tab(tab_id);
    }

    pub fn close_tab(&mut self, tab_id: &str) {
        self.inner.close_tab(tab_id);
    }

    pub fn go_back(&mut self) -> bool {
        self.inner.go_back()
    }

    pub fn go_forward(&mut self) -> bool {
        self.inner.go_forward()
    }

    pub fn can_go_back(&self) -> bool {
        self.inner.can_go_back()
    }

    pub fn can_go_forward(&self) -> bool {
        self.inner.can_go_forward()
    }

    pub fn toggle_split_view(&mut self) -> bool {
        self.inner.toggle_split_view()
    }

    pub fn is_split_view(&self) -> bool {
        self.inner.is_split_view()
    }

    pub fn toggle_sidebar(&mut self) -> bool {
        self.inner.toggle_sidebar()
    }

    pub fn is_sidebar_open(&self) -> bool {
        self.inner.is_sidebar_open()
    }

    pub fn toggle_folder(&mut self, path: &str) {
        self.inner.toggle_folder(path);
    }

    pub fn create_new_note(&mut self, folder_prefix: &str) -> ffi::TabDescriptor {
        map_tab(self.inner.create_new_note(folder_prefix))
    }

    pub fn create_new_folder(&mut self, parent_prefix: &str) -> bool {
        self.inner.create_new_folder(parent_prefix)
    }

    pub fn create_new_membrane(&mut self, folder_prefix: &str) -> ffi::TabDescriptor {
        map_tab(self.inner.create_new_membrane(folder_prefix))
    }

    pub fn delete_entry(&mut self, path: &str) -> bool {
        self.inner.delete_entry(path)
    }

    pub fn confirm_before_delete(&self) -> bool {
        self.inner.confirm_before_delete()
    }

    pub fn set_confirm_before_delete(&mut self, confirm: bool) {
        self.inner.set_confirm_before_delete(confirm);
    }

    pub fn word_count(&self) -> usize {
        self.inner.word_count()
    }

    pub fn char_count(&self) -> usize {
        self.inner.char_count()
    }

    pub fn visible_tree_items(&self) -> Vec<ffi::TreeItemDto> {
        self.inner
            .visible_tree_items()
            .into_iter()
            .map(|item| ffi::TreeItemDto {
                id: item.id,
                name: item.name,
                path: item.path,
                is_folder: item.is_folder,
                is_expanded: item.is_expanded,
                indent_level: item.indent_level,
                is_active: item.is_active,
                icon: item.icon,
            })
            .collect()
    }

    pub fn vault_name(&self) -> String {
        self.inner.vault_name().to_string()
    }

    pub fn cycle_theme(&mut self) -> String {
        self.inner.cycle_theme()
    }

    pub fn active_theme_name(&self) -> String {
        self.inner.active_theme_name().to_string()
    }

    pub fn active_theme_rcss(&self) -> String {
        self.inner.active_theme_rcss()
    }

    pub fn renderer_preference(&self) -> String {
        self.inner.renderer_preference().to_string()
    }

    pub fn set_renderer_preference(&mut self, mode: &str) -> String {
        self.inner.set_renderer_preference(mode).to_string()
    }

    pub fn render_software_viewport(
        &mut self,
        tab_id: &str,
        width: u32,
        height: u32,
        dt_secs: f32,
        out_rgba: &mut Vec<u8>,
    ) -> bool {
        self.inner
            .render_software_viewport(tab_id, width, height, dt_secs, out_rgba)
    }

    pub fn toggle_editor_mode(&mut self) -> String {
        self.inner.toggle_editor_mode()
    }

    pub fn editor_mode_label(&self) -> String {
        self.inner.editor_mode_label().to_string()
    }

    pub fn is_source_mode(&self) -> bool {
        self.inner.is_source_mode()
    }

    pub fn send_viewport_text(&mut self, tab_id: &str, text: &str) -> bool {
        self.inner.send_viewport_text(tab_id, text)
    }

    pub fn take_clipboard_out(&mut self) -> String {
        self.inner.take_clipboard_out()
    }

    pub fn set_view_mode(&mut self, mode: &str) -> String {
        self.inner.set_view_mode(mode).to_string()
    }

    pub fn view_mode_str(&self) -> String {
        self.inner.view_mode_str().to_string()
    }

    pub fn graph_is_sleeping(&self) -> bool {
        self.inner.graph_is_sleeping()
    }

    pub fn graph_reheat(&mut self) {
        self.inner.graph_reheat();
    }

    pub fn graph_selected_node_id(&self) -> String {
        self.inner.graph_selected_node_id()
    }

    pub fn graph_add_node(&mut self) -> String {
        self.inner.graph_add_node()
    }

    pub fn graph_delete_selected(&mut self) -> bool {
        self.inner.graph_delete_selected()
    }

    pub fn graph_toggle_hide_orphans(&mut self) -> bool {
        self.inner.graph_toggle_hide_orphans()
    }

    pub fn graph_toggle_hide_unresolved(&mut self) -> bool {
        self.inner.graph_toggle_hide_unresolved()
    }

    pub fn graph_unpin_selected(&mut self) -> bool {
        self.inner.graph_unpin_selected()
    }

    pub fn graph_start_connect(&mut self) -> bool {
        self.inner.graph_start_connect()
    }

    pub fn graph_set_selected_color(&mut self, hex: &str) {
        self.inner.graph_set_selected_color(hex);
    }

    pub fn graph_adjust_selected_radius(&mut self, delta: f32) {
        self.inner.graph_adjust_selected_radius(delta);
    }

    pub fn graph_zoom(&mut self, delta: f32) {
        self.inner.graph_zoom(delta);
    }

    pub fn graph_save_grafo(&mut self) -> String {
        self.inner.graph_save_grafo()
    }

    pub fn canvas_selected_node_id(&self) -> String {
        self.inner.canvas_selected_node_id()
    }

    pub fn canvas_selected_node_text(&self) -> String {
        self.inner.canvas_selected_node_text()
    }

    pub fn canvas_add_text_card(&mut self) -> String {
        self.inner.canvas_add_text_card()
    }

    pub fn canvas_add_note_card(&mut self, path: &str) -> String {
        self.inner.canvas_add_note_card(path)
    }

    pub fn canvas_delete_selected(&mut self) -> bool {
        self.inner.canvas_delete_selected()
    }

    pub fn canvas_update_selected_text(&mut self, new_text: &str) -> bool {
        self.inner.canvas_update_selected_text(new_text)
    }

    pub fn canvas_start_connect(&mut self) -> bool {
        self.inner.canvas_start_connect()
    }

    pub fn canvas_zoom(&mut self, delta: f32) {
        self.inner.canvas_zoom(delta);
    }

    pub fn canvas_fit_all(&mut self) {
        self.inner.canvas_fit_all();
    }

    pub fn quick_open(&mut self, mode: &str) {
        self.inner.quick_open(mode);
    }

    pub fn quick_close(&mut self) {
        self.inner.quick_close();
    }

    pub fn quick_is_open(&self) -> bool {
        self.inner.quick_is_open()
    }

    pub fn quick_mode_str(&self) -> String {
        self.inner.quick_mode_str().to_string()
    }

    pub fn quick_set_query(&mut self, query: &str) {
        self.inner.quick_set_query(query);
    }

    pub fn quick_select_next(&mut self) {
        self.inner.quick_select_next();
    }

    pub fn quick_select_prev(&mut self) {
        self.inner.quick_select_prev();
    }

    pub fn quick_items(&self) -> Vec<ffi::QuickItemDto> {
        self.inner
            .quick_items()
            .into_iter()
            .map(|q| ffi::QuickItemDto {
                id: q.id,
                title: q.title,
                subtitle: q.subtitle,
                icon: q.icon,
                action_id: q.action_id,
                is_selected: q.is_selected,
            })
            .collect()
    }

    pub fn quick_execute_selected(&mut self) -> String {
        self.inner.quick_execute_selected()
    }

    pub fn quick_execute_item(&mut self, id: &str) -> String {
        self.inner.quick_execute_item(id)
    }

    pub fn settings_open(&mut self) {
        self.inner.settings_open();
    }

    pub fn settings_close(&mut self) {
        self.inner.settings_close();
    }

    pub fn settings_toggle(&mut self) {
        self.inner.settings_toggle();
    }

    pub fn settings_is_open(&self) -> bool {
        self.inner.settings_is_open()
    }

    pub fn settings_active_tab(&self) -> i32 {
        self.inner.settings_active_tab()
    }

    pub fn settings_select_tab(&mut self, index: i32) {
        self.inner.settings_select_tab(index);
    }

    pub fn settings_snapshot(&self) -> ffi::SettingsDto {
        let s = self.inner.settings_snapshot();
        ffi::SettingsDto {
            font_size: s.font_size,
            tab_size: s.tab_size,
            line_wrapping: s.line_wrapping,
            default_live_preview: s.default_live_preview,
            compact_mode: s.compact_mode,
            confirm_before_delete: s.confirm_before_delete,
            renderer_mode: s.renderer_mode,
            theme_name: s.theme_name,
            version: s.version,
        }
    }

    pub fn settings_adjust_font_size(&mut self, delta: i32) -> u32 {
        self.inner.settings_adjust_font_size(delta)
    }

    pub fn settings_adjust_tab_size(&mut self, delta: i32) -> u32 {
        self.inner.settings_adjust_tab_size(delta)
    }

    pub fn settings_toggle_line_wrapping(&mut self) -> bool {
        self.inner.settings_toggle_line_wrapping()
    }

    pub fn settings_toggle_live_preview(&mut self) -> bool {
        self.inner.settings_toggle_live_preview()
    }

    pub fn settings_toggle_compact_mode(&mut self) -> bool {
        self.inner.settings_toggle_compact_mode()
    }

    pub fn grimoire_modal_open(&mut self) {
        self.inner.grimoire_modal_open();
    }

    pub fn grimoire_modal_close(&mut self) {
        self.inner.grimoire_modal_close();
    }

    pub fn grimoire_modal_is_open(&self) -> bool {
        self.inner.grimoire_modal_is_open()
    }

    pub fn list_grimoires(&self) -> Vec<ffi::GrimoireDto> {
        self.inner
            .list_grimoires()
            .into_iter()
            .map(|g| ffi::GrimoireDto {
                name: g.name,
                path: g.path,
                is_active: g.is_active,
            })
            .collect()
    }

    pub fn switch_grimoire(&mut self, path: &str) -> bool {
        self.inner.switch_grimoire(path)
    }

    pub fn create_grimoire_in_default(&mut self, name: &str) -> String {
        self.inner.create_grimoire_in_default(name)
    }

    pub fn sticker_modal_open(&mut self) {
        self.inner.sticker_modal_open();
    }

    pub fn sticker_modal_close(&mut self) {
        self.inner.sticker_modal_close();
    }

    pub fn sticker_modal_is_open(&self) -> bool {
        self.inner.sticker_modal_is_open()
    }

    pub fn sticker_categories(&self) -> Vec<String> {
        self.inner.sticker_categories()
    }

    pub fn sticker_search(&self, query: &str, category: &str) -> Vec<ffi::StickerDto> {
        self.inner
            .sticker_search(query, category)
            .into_iter()
            .map(|s| ffi::StickerDto {
                id: s.id,
                name: s.name,
                category: s.category,
                glyph: s.glyph,
            })
            .collect()
    }

    pub fn sticker_insert(&mut self, glyph: &str) -> bool {
        self.inner.sticker_insert(glyph)
    }

    pub fn sync_open(&mut self) {
        self.inner.sync_open();
    }

    pub fn sync_close(&mut self) {
        self.inner.sync_close();
    }

    pub fn sync_is_open(&self) -> bool {
        self.inner.sync_is_open()
    }

    pub fn sync_generate_room(&mut self) -> String {
        self.inner.sync_generate_room()
    }

    pub fn sync_join_room(&mut self, code: &str, user_name: &str) -> String {
        self.inner.sync_join_room(code, user_name)
    }

    pub fn sync_leave_room(&mut self) {
        self.inner.sync_leave_room();
    }

    pub fn sync_status_info(&self) -> ffi::SyncStatusDto {
        let s = self.inner.sync_status_info();
        ffi::SyncStatusDto {
            room_code: s.room_code,
            is_connected: s.is_connected,
            status_message: s.status_message,
            peer_count: s.peer_count,
        }
    }

    pub fn send_touch_event(&mut self, kind: u8, finger_id: u64, x: f32, y: f32) -> bool {
        self.inner.send_touch_event(kind, finger_id, x, y)
    }

    pub fn send_viewport_input(&mut self, tab_id: &str, input: ffi::ViewportInput) -> bool {
        self.inner.send_viewport_input(
            tab_id,
            EngineViewportInput {
                kind: input.kind,
                x: input.x,
                y: input.y,
                dx: input.dx,
                dy: input.dy,
                button_or_key: input.button_or_key,
                modifiers: input.modifiers,
            },
        )
    }

    pub fn dispatch_rml_action(&mut self, plugin_id: &str, action_id: &str, payload: &str) {
        self.inner.dispatch_rml_action(plugin_id, action_id, payload);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ffi_bridge_roundtrip() {
        let host = create_engine("");
        assert!(!host.vault_name().is_empty());
        let tabs = host.list_tabs();
        assert!(!tabs.is_empty());
        let rcss = host.active_theme_rcss();
        assert!(rcss.contains("background-color"));
    }
}
