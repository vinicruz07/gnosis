// Gnosis UI Shell em C++ (SDL3 + RmlUi) conectada ao Core 100% Safe Rust via cxx.
//
// Recursos da Fase 23:
// - Sidebar hierarquica (pastas/notas/membranas, criar nota/pasta/membrana, alternar sidebar).
// - TabBar com selecao/fechamento de abas, historico (Voltar/Avancar) e Split View.
// - StatusBar com Grimorio ativo, metricas (palavras/caracteres), tema clicavel e renderer.
// - Menu de Contexto (botao direito) e ConfirmDeleteModal ("Nao perguntar novamente").

#include <SDL3/SDL.h>
#include <SDL3/SDL_main.h>
#include <RmlUi/Core.h>
#include <RmlUi_Platform_SDL.h>
#include <RmlUi_Renderer_SDL.h>
#include "custom_viewport.hpp"
#include "gnosis-ffi/src/lib.rs.h"

#include <algorithm>
#include <cstdint>
#include <fstream>
#include <functional>
#include <iostream>
#include <memory>
#include <sstream>
#include <string>
#include <vector>

namespace {

std::string read_text_file(const std::string& path) {
    std::ifstream ifs(path);
    if (!ifs.is_open()) {
        return {};
    }
    std::ostringstream ss;
    ss << ifs.rdbuf();
    return ss.str();
}

std::string resolve_asset_dir() {
    if (!read_text_file("assets/app.rml").empty()) {
        return "assets";
    }
    if (!read_text_file("ui-cpp/assets/app.rml").empty()) {
        return "ui-cpp/assets";
    }
    return "assets";
}

std::string escape_rml(const std::string& s) {
    std::string out;
    out.reserve(s.size());
    for (char c : s) {
        switch (c) {
            case '&': out += "&amp;"; break;
            case '<': out += "&lt;"; break;
            case '>': out += "&gt;"; break;
            case '"': out += "&quot;"; break;
            default: out.push_back(c); break;
        }
    }
    return out;
}

std::string build_base_layout_rcss() {
#ifdef _WIN32
    const std::string font_rule = "    font-family: Segoe UI;\n";
#else
    const std::string font_rule = "    font-family: DejaVu Sans;\n";
#endif
    return "body, div, span, p, h1, input {\n" + font_rule + "}\nbody {\n" + font_rule + R"(
    font-size: 14px;
    width: 100%;
    height: 100%;
    margin: 0;
    padding: 0;
}
.app-shell {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
}
.workspace-row {
    display: flex;
    flex-direction: row;
    flex: 1;
    overflow: hidden;
}
.main-column {
    flex: 1;
    display: flex;
    flex-direction: column;
    height: 100%;
    overflow: hidden;
}
.editor-host {
    flex: 1;
    padding: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
}
.editor-header {
    height: 36px;
    padding: 0 16px;
    border-bottom-width: 1px;
    display: flex;
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
    flex-shrink: 0;
    font-size: 13px;
    font-weight: bold;
}
.viewport-surface {
    flex: 1;
    width: 100%;
    height: 100%;
    cursor: text;
}
.surface {
    border-radius: 6px;
}
.border-line {
    border-color: #232533;
}
h1 {
    font-size: 20px;
    font-weight: bold;
    margin: 0 0 8px 0;
}
p {
    margin: 0 0 6px 0;
    line-height: 1.5;
}
)";
}

class LambdaListener final : public Rml::EventListener {
public:
    explicit LambdaListener(std::function<void(Rml::Event&)> fn) : fn_(std::move(fn)) {}
    void ProcessEvent(Rml::Event& event) override {
        if (fn_) {
            fn_(event);
        }
    }
private:
    std::function<void(Rml::Event&)> fn_;
};

class GnosisShell {
public:
    GnosisShell(
        gnosis::GnosisHost& engine,
        Rml::ElementDocument* doc,
        const std::string& asset_dir,
        const std::string& renderer_label
    )
        : engine_(engine),
          doc_(doc),
          asset_dir_(asset_dir),
          renderer_label_(renderer_label) {
        static_sidebar_rcss_ = read_text_file(asset_dir_ + "/sidebar.rcss");
        static_tabbar_rcss_ = read_text_file(asset_dir_ + "/tabbar.rcss");
        if (doc_) {
            if (auto* qr = dynamic_cast<gnosis_ui::CustomViewportElement*>(doc_->GetElementById("sync-qr-viewport"))) {
                qr->set_active_tab_id("__qr__");
            }
        }
        bind_static_events();
        apply_theme();
        refresh_all();
    }

    void apply_theme() {
        if (!doc_) {
            return;
        }
        const std::string combined =
            build_base_layout_rcss() + "\n" +
            static_sidebar_rcss_ + "\n" +
            static_tabbar_rcss_ + "\n" +
            std::string(engine_.active_theme_rcss());
        auto sheet = Rml::Factory::InstanceStyleSheetString(combined);
        if (sheet) {
            doc_->SetStyleSheetContainer(std::move(sheet));
        }
    }

    void cycle_theme() {
        engine_.cycle_theme();
        apply_theme();
        mark_viewport_dirty();
        refresh_statusbar();
    }

    void toggle_editor_mode() {
        engine_.toggle_editor_mode();
        refresh_editor_mode_badge();
        mark_viewport_dirty();
    }

    void mark_viewport_dirty() {
        if (auto* vp = viewport()) {
            vp->mark_dirty();
        }
    }

    gnosis_ui::CustomViewportElement* viewport() const {
        if (!doc_) {
            return nullptr;
        }
        return dynamic_cast<gnosis_ui::CustomViewportElement*>(doc_->GetElementById("main-viewport"));
    }

    std::string active_tab_id() const {
        return active_tab_id_;
    }

    void refresh_editor_mode_badge() {
        if (!doc_) {
            return;
        }
        if (auto* btn = doc_->GetElementById("btn-editor-mode")) {
            const std::string label = engine_.is_source_mode()
                ? "Fonte Bruta (Ctrl+E)"
                : "Live Preview (Ctrl+E)";
            btn->SetInnerRML(label);
        }
    }

    void refresh_huds() {
        if (!doc_) {
            return;
        }
        const std::string mode(engine_.view_mode_str());
        const bool is_graph = (mode == "graph");
        const bool is_membrane = (mode == "membrane");

        if (auto* gh = doc_->GetElementById("graph-hud")) {
            gh->SetClass("open", is_graph);
        }
        if (auto* mh = doc_->GetElementById("membrane-hud")) {
            mh->SetClass("open", is_membrane);
        }
        if (auto* btn_em = doc_->GetElementById("btn-editor-mode")) {
            btn_em->SetProperty("display", (is_graph || is_membrane) ? "none" : "inline-block");
        }
        if (auto* btn_gv = doc_->GetElementById("btn-graph-view")) {
            btn_gv->SetClass("active", is_graph);
        }
        refresh_graph_status();
    }

    void refresh_graph_status() {
        if (!doc_) {
            return;
        }
        if (auto* pill = doc_->GetElementById("graph-status-pill")) {
            pill->SetInnerRML(engine_.graph_is_sleeping() ? "Auto-Sleep (0% CPU)" : "60 FPS (Ativa)");
        }
    }

    void tick_physics() {
        if (std::string(engine_.view_mode_str()) == "graph" && !engine_.graph_is_sleeping()) {
            mark_viewport_dirty();
            refresh_graph_status();
        }
    }

    void refresh_all() {
        refresh_sidebar();
        refresh_tabs();
        refresh_statusbar();
        refresh_huds();
        refresh_editor_mode_badge();
        mark_viewport_dirty();
    }

    void refresh_sidebar() {
        if (!doc_) {
            return;
        }
        if (auto* sb = doc_->GetElementById("sidebar-panel")) {
            sb->SetClass("collapsed", !engine_.is_sidebar_open());
        }
        if (auto* btn_g = doc_->GetElementById("btn-grimoire")) {
            btn_g->SetInnerRML(escape_rml(std::string(engine_.vault_name())));
        }

        auto* container = doc_->GetElementById("file-tree-container");
        if (!container) {
            return;
        }

        tree_listeners_.clear();
        container->SetInnerRML("");

        auto items = engine_.visible_tree_items();
        for (size_t i = 0; i < items.size(); ++i) {
            const auto& item = items[i];
            auto el = doc_->CreateElement("div");
            if (!el) {
                continue;
            }
            el->SetClass("tree-item", true);
            if (item.is_active) {
                el->SetClass("surface", true);
                el->SetClass("active", true);
            }
            const int pad_left = 8 + item.indent_level * 14;
            el->SetProperty("padding-left", std::to_string(pad_left) + "px");

            std::string prefix;
            if (item.is_folder) {
                prefix = item.is_expanded ? "[-] " : "[+] ";
            } else if (!item.icon.empty()) {
                prefix = std::string(item.icon) + " ";
            } else {
                prefix = "* ";
            }

            el->SetInnerRML(escape_rml(prefix + std::string(item.name)));

            const std::string item_path(item.path);
            const std::string item_name(item.name);
            const bool is_folder = item.is_folder;

            auto click_cb = std::make_unique<LambdaListener>([this, item_path, is_folder](Rml::Event& ev) {
                ev.StopPropagation();
                close_context_menu();
                if (is_folder) {
                    engine_.toggle_folder(item_path);
                } else {
                    engine_.open_note_tab(item_path);
                }
                refresh_all();
            });
            el->AddEventListener(Rml::EventId::Click, click_cb.get());
            tree_listeners_.push_back(std::move(click_cb));

            auto rclick_cb = std::make_unique<LambdaListener>([this, item_path, item_name, is_folder](Rml::Event& ev) {
                const int button = ev.GetParameter<int>("button", 0);
                if (button == 1) {
                    ev.StopPropagation();
                    const float mx = ev.GetParameter<float>("mouse_x", 0.0f);
                    const float my = ev.GetParameter<float>("mouse_y", 0.0f);
                    std::string folder_ctx = item_path;
                    if (!is_folder) {
                        auto slash = item_path.rfind('/');
                        folder_ctx = (slash == std::string::npos) ? "" : item_path.substr(0, slash);
                    }
                    open_context_menu(mx, my, item_path, item_name, folder_ctx);
                }
            });
            el->AddEventListener(Rml::EventId::Mousedown, rclick_cb.get());
            tree_listeners_.push_back(std::move(rclick_cb));

            container->AppendChild(std::move(el));
        }
    }

    void refresh_tabs() {
        if (!doc_) {
            return;
        }
        auto* container = doc_->GetElementById("tabs-container");
        if (!container) {
            return;
        }

        tab_listeners_.clear();
        container->SetInnerRML("");

        auto tabs = engine_.list_tabs();
        std::string active_title = "Gnosis";

        for (const auto& tab : tabs) {
            if (tab.is_active) {
                active_title = std::string(tab.title);
                active_tab_id_ = std::string(tab.id);
            }
            auto el = doc_->CreateElement("div");
            if (!el) {
                continue;
            }
            el->SetClass("tab-item", true);
            el->SetClass("surface", true);
            if (tab.is_active) {
                el->SetClass("active", true);
            }

            const std::string tab_id(tab.id);
            std::string label = std::string(tab.title);
            if (tab.is_dirty) {
                label += " *";
            }

            auto title_span = doc_->CreateElement("span");
            title_span->SetInnerRML(escape_rml(label));
            el->AppendChild(std::move(title_span));

            auto close_span = doc_->CreateElement("span");
            close_span->SetClass("tab-close", true);
            close_span->SetClass("text-muted", true);
            close_span->SetInnerRML("x");

            auto close_cb = std::make_unique<LambdaListener>([this, tab_id](Rml::Event& ev) {
                ev.StopPropagation();
                engine_.close_tab(tab_id);
                refresh_all();
            });
            close_span->AddEventListener(Rml::EventId::Click, close_cb.get());
            tab_listeners_.push_back(std::move(close_cb));
            el->AppendChild(std::move(close_span));

            auto sel_cb = std::make_unique<LambdaListener>([this, tab_id](Rml::Event& ev) {
                ev.StopPropagation();
                engine_.select_tab(tab_id);
                refresh_all();
            });
            el->AddEventListener(Rml::EventId::Click, sel_cb.get());
            tab_listeners_.push_back(std::move(sel_cb));

            container->AppendChild(std::move(el));
        }

        if (auto* title_el = doc_->GetElementById("active-note-title")) {
            title_el->SetInnerRML(escape_rml(active_title));
        }
        if (auto* vp = viewport()) {
            vp->set_active_tab_id(active_tab_id_);
            vp->mark_dirty();
        }
        refresh_editor_mode_badge();
    }

    void refresh_statusbar() {
        if (!doc_) {
            return;
        }
        if (auto* v = doc_->GetElementById("status-vault")) {
            v->SetInnerRML("Grimorio: " + escape_rml(std::string(engine_.vault_name())));
        }
        if (auto* m = doc_->GetElementById("status-metrics")) {
            m->SetInnerRML(
                std::to_string(engine_.word_count()) + " palavras | " +
                std::to_string(engine_.char_count()) + " caracteres"
            );
        }
        if (auto* t = doc_->GetElementById("status-theme")) {
            t->SetInnerRML("Tema: " + escape_rml(std::string(engine_.active_theme_name())));
        }
        if (auto* r = doc_->GetElementById("status-renderer")) {
            r->SetInnerRML(escape_rml(renderer_label_));
        }
    }

private:
    void bind_click(const std::string& id, std::function<void(Rml::Event&)> fn) {
        if (!doc_) {
            return;
        }
        if (auto* el = doc_->GetElementById(id)) {
            auto listener = std::make_unique<LambdaListener>(std::move(fn));
            el->AddEventListener(Rml::EventId::Click, listener.get());
            static_listeners_.push_back(std::move(listener));
        }
    }

    void bind_static_events() {
        bind_click("btn-toggle-sidebar", [this](Rml::Event&) {
            engine_.toggle_sidebar();
            refresh_sidebar();
        });
        bind_click("btn-back", [this](Rml::Event&) {
            if (engine_.go_back()) {
                refresh_all();
            }
        });
        bind_click("btn-forward", [this](Rml::Event&) {
            if (engine_.go_forward()) {
                refresh_all();
            }
        });
        bind_click("btn-split-view", [this](Rml::Event&) {
            engine_.toggle_split_view();
            refresh_tabs();
        });
        bind_click("btn-new-note", [this](Rml::Event&) {
            engine_.create_new_note("");
            refresh_all();
        });
        bind_click("btn-new-folder", [this](Rml::Event&) {
            engine_.create_new_folder("");
            refresh_sidebar();
        });
        bind_click("btn-new-membrane", [this](Rml::Event&) {
            engine_.create_new_membrane("");
            refresh_all();
        });
        bind_click("status-theme", [this](Rml::Event&) {
            cycle_theme();
        });
        bind_click("btn-editor-mode", [this](Rml::Event&) {
            toggle_editor_mode();
        });
        bind_click("btn-graph-view", [this](Rml::Event&) {
            if (std::string(engine_.view_mode_str()) == "graph") {
                engine_.set_view_mode("document");
            } else {
                engine_.set_view_mode("graph");
            }
            mark_viewport_dirty();
            refresh_huds();
        });

        // Botoes do HUD do Grafo 2D
        bind_click("btn-graph-reheat", [this](Rml::Event& ev) {
            ev.StopPropagation();
            engine_.graph_reheat();
            mark_viewport_dirty();
            refresh_graph_status();
        });
        bind_click("btn-graph-add", [this](Rml::Event& ev) {
            ev.StopPropagation();
            engine_.graph_add_node();
            mark_viewport_dirty();
            refresh_graph_status();
        });
        bind_click("btn-graph-connect", [this](Rml::Event& ev) {
            ev.StopPropagation();
            engine_.graph_start_connect();
            mark_viewport_dirty();
        });
        bind_click("btn-graph-unpin", [this](Rml::Event& ev) {
            ev.StopPropagation();
            engine_.graph_unpin_selected();
            mark_viewport_dirty();
        });
        bind_click("btn-graph-del", [this](Rml::Event& ev) {
            ev.StopPropagation();
            engine_.graph_delete_selected();
            mark_viewport_dirty();
        });
        bind_click("btn-graph-orphans", [this](Rml::Event& ev) {
            ev.StopPropagation();
            engine_.graph_toggle_hide_orphans();
            mark_viewport_dirty();
        });
        bind_click("btn-graph-save", [this](Rml::Event& ev) {
            ev.StopPropagation();
            if (!engine_.graph_save_grafo().empty()) {
                refresh_sidebar();
            }
        });
        bind_click("btn-graph-zoom-in", [this](Rml::Event& ev) {
            ev.StopPropagation();
            engine_.graph_zoom(1.0f);
            mark_viewport_dirty();
        });
        bind_click("btn-graph-zoom-out", [this](Rml::Event& ev) {
            ev.StopPropagation();
            engine_.graph_zoom(-1.0f);
            mark_viewport_dirty();
        });
        bind_click("btn-graph-c1", [this](Rml::Event& ev) { ev.StopPropagation(); engine_.graph_set_selected_color("#89b4fa"); mark_viewport_dirty(); });
        bind_click("btn-graph-c2", [this](Rml::Event& ev) { ev.StopPropagation(); engine_.graph_set_selected_color("#a6e3a1"); mark_viewport_dirty(); });
        bind_click("btn-graph-c3", [this](Rml::Event& ev) { ev.StopPropagation(); engine_.graph_set_selected_color("#f9e2af"); mark_viewport_dirty(); });
        bind_click("btn-graph-c4", [this](Rml::Event& ev) { ev.StopPropagation(); engine_.graph_set_selected_color("#cba6f7"); mark_viewport_dirty(); });
        bind_click("btn-graph-c5", [this](Rml::Event& ev) { ev.StopPropagation(); engine_.graph_set_selected_color("#f38ba8"); mark_viewport_dirty(); });
        bind_click("btn-graph-r-plus", [this](Rml::Event& ev) { ev.StopPropagation(); engine_.graph_adjust_selected_radius(3.0f); mark_viewport_dirty(); });
        bind_click("btn-graph-r-minus", [this](Rml::Event& ev) { ev.StopPropagation(); engine_.graph_adjust_selected_radius(-3.0f); mark_viewport_dirty(); });

        // Botoes do HUD da Membrana
        bind_click("btn-mem-add-card", [this](Rml::Event& ev) {
            ev.StopPropagation();
            engine_.canvas_add_text_card();
            mark_viewport_dirty();
        });
        bind_click("btn-mem-add-note", [this](Rml::Event& ev) {
            ev.StopPropagation();
            engine_.canvas_add_note_card("");
            mark_viewport_dirty();
        });
        bind_click("btn-mem-connect", [this](Rml::Event& ev) {
            ev.StopPropagation();
            engine_.canvas_start_connect();
            mark_viewport_dirty();
        });
        bind_click("btn-mem-del", [this](Rml::Event& ev) {
            ev.StopPropagation();
            engine_.canvas_delete_selected();
            mark_viewport_dirty();
        });
        bind_click("btn-mem-fit", [this](Rml::Event& ev) {
            ev.StopPropagation();
            engine_.canvas_fit_all();
            mark_viewport_dirty();
        });
        bind_click("btn-mem-zoom-in", [this](Rml::Event& ev) {
            ev.StopPropagation();
            engine_.canvas_zoom(1.0f);
            mark_viewport_dirty();
        });
        bind_click("btn-mem-zoom-out", [this](Rml::Event& ev) {
            ev.StopPropagation();
            engine_.canvas_zoom(-1.0f);
            mark_viewport_dirty();
        });
        bind_click("btn-mem-edit", [this](Rml::Event& ev) {
            ev.StopPropagation();
            if (engine_.canvas_selected_node_id().empty()) {
                return;
            }
            if (auto* bar = doc_->GetElementById("membrane-edit-bar")) {
                bar->SetClass("open", true);
            }
            if (auto* inp = doc_->GetElementById("membrane-edit-input")) {
                inp->SetAttribute("value", std::string(engine_.canvas_selected_node_text()));
                inp->Focus();
            }
        });
        bind_click("btn-mem-save-edit", [this](Rml::Event& ev) {
            ev.StopPropagation();
            if (auto* inp = doc_->GetElementById("membrane-edit-input")) {
                const Rml::String val = inp->GetAttribute<Rml::String>("value", "");
                engine_.canvas_update_selected_text(val);
            }
            if (auto* bar = doc_->GetElementById("membrane-edit-bar")) {
                bar->SetClass("open", false);
            }
            mark_viewport_dirty();
        });
        bind_click("btn-mem-cancel-edit", [this](Rml::Event& ev) {
            ev.StopPropagation();
            if (auto* bar = doc_->GetElementById("membrane-edit-bar")) {
                bar->SetClass("open", false);
            }
        });

        // Fecha menu de contexto ao clicar em qualquer outro lugar do app
        bind_click("app-root", [this](Rml::Event&) {
            close_context_menu();
        });
        if (doc_) {
            if (auto* ft = doc_->GetElementById("file-tree-container")) {
                auto rclick_empty = std::make_unique<LambdaListener>([this](Rml::Event& ev) {
                    const int button = ev.GetParameter<int>("button", 0);
                    if (button == 1) {
                        ev.StopPropagation();
                        const float mx = ev.GetParameter<float>("mouse_x", 0.0f);
                        const float my = ev.GetParameter<float>("mouse_y", 0.0f);
                        open_context_menu(mx, my, "", "", "");
                    }
                });
                ft->AddEventListener(Rml::EventId::Mousedown, rclick_empty.get());
                static_listeners_.push_back(std::move(rclick_empty));
            }
            for (const char* mid : {"confirm-delete-modal", "quick-modal", "settings-modal", "grimoire-modal", "sticker-modal", "sync-modal"}) {
                bind_click(mid, [this](Rml::Event& ev) {
                    if (ev.GetTargetElement() == ev.GetCurrentElement()) {
                        close_all_modals();
                    }
                });
            }
        }

        // Acoes do Menu de Contexto
        bind_click("ctx-new-note", [this](Rml::Event& ev) {
            ev.StopPropagation();
            const std::string folder = ctx_folder_prefix_;
            close_context_menu();
            engine_.create_new_note(folder);
            refresh_all();
        });
        bind_click("ctx-new-folder", [this](Rml::Event& ev) {
            ev.StopPropagation();
            const std::string folder = ctx_folder_prefix_;
            close_context_menu();
            engine_.create_new_folder(folder);
            refresh_sidebar();
        });
        bind_click("ctx-new-membrane", [this](Rml::Event& ev) {
            ev.StopPropagation();
            const std::string folder = ctx_folder_prefix_;
            close_context_menu();
            engine_.create_new_membrane(folder);
            refresh_all();
        });
        bind_click("ctx-delete", [this](Rml::Event& ev) {
            ev.StopPropagation();
            const std::string target = ctx_target_path_;
            const std::string name = ctx_target_name_;
            close_context_menu();
            if (target.empty()) {
                return;
            }
            if (!engine_.confirm_before_delete()) {
                engine_.delete_entry(target);
                refresh_all();
            } else {
                open_confirm_delete(target, name);
            }
        });

        // Modal de Confirmacao de Exclusao
        bind_click("chk-dont-ask", [this](Rml::Event& ev) {
            ev.StopPropagation();
            dont_ask_again_ = !dont_ask_again_;
            if (auto* chk = doc_->GetElementById("chk-dont-ask")) {
                chk->SetInnerRML(dont_ask_again_ ? "[x] Nao perguntar novamente" : "[ ] Nao perguntar novamente");
            }
        });
        bind_click("btn-cancel-delete", [this](Rml::Event& ev) {
            ev.StopPropagation();
            close_confirm_delete();
        });
        bind_click("btn-confirm-delete", [this](Rml::Event& ev) {
            ev.StopPropagation();
            if (dont_ask_again_) {
                engine_.set_confirm_before_delete(false);
            }
            const std::string target = pending_delete_path_;
            close_confirm_delete();
            if (!target.empty()) {
                engine_.delete_entry(target);
                refresh_all();
            }
        });

        // Abertura de Settings, Grimorios e Sync pelos botoes do Shell
        bind_click("btn-settings", [this](Rml::Event&) { open_settings(); });
        bind_click("btn-grimoire", [this](Rml::Event&) { open_grimoires(); });
        bind_click("status-sync", [this](Rml::Event&) { open_sync(); });

        // Quick Switcher / Paleta de Comandos
        bind_click("btn-quick-close", [this](Rml::Event&) {
            engine_.quick_close();
            refresh_quick_modal();
        });
        if (doc_) {
            if (auto* qinp = doc_->GetElementById("quick-input")) {
                auto on_change = std::make_unique<LambdaListener>([this](Rml::Event&) {
                    if (auto* el = doc_->GetElementById("quick-input")) {
                        const Rml::String val = el->GetAttribute<Rml::String>("value", "");
                        engine_.quick_set_query(val);
                        refresh_quick_list_only();
                    }
                });
                qinp->AddEventListener(Rml::EventId::Change, on_change.get());
                static_listeners_.push_back(std::move(on_change));
            }
        }

        // Settings Modal
        bind_click("btn-settings-close", [this](Rml::Event&) {
            engine_.settings_close();
            refresh_settings_modal();
        });
        for (int i = 0; i < 4; ++i) {
            bind_click("btn-set-tab-" + std::to_string(i), [this, i](Rml::Event&) {
                engine_.settings_select_tab(i);
                refresh_settings_modal();
            });
        }
        bind_click("btn-set-font-minus", [this](Rml::Event&) {
            engine_.settings_adjust_font_size(-1);
            mark_viewport_dirty();
            refresh_settings_modal();
        });
        bind_click("btn-set-font-plus", [this](Rml::Event&) {
            engine_.settings_adjust_font_size(1);
            mark_viewport_dirty();
            refresh_settings_modal();
        });
        bind_click("btn-set-tab-minus", [this](Rml::Event&) {
            engine_.settings_adjust_tab_size(-1);
            refresh_settings_modal();
        });
        bind_click("btn-set-tab-plus", [this](Rml::Event&) {
            engine_.settings_adjust_tab_size(1);
            refresh_settings_modal();
        });
        bind_click("btn-set-wrap", [this](Rml::Event&) {
            engine_.settings_toggle_line_wrapping();
            refresh_settings_modal();
        });
        bind_click("btn-set-live", [this](Rml::Event&) {
            engine_.settings_toggle_live_preview();
            refresh_settings_modal();
        });
        bind_click("btn-set-compact", [this](Rml::Event&) {
            engine_.settings_toggle_compact_mode();
            update_responsive_layout(last_win_w_);
            refresh_settings_modal();
        });
        bind_click("btn-set-confirm-del", [this](Rml::Event&) {
            engine_.set_confirm_before_delete(!engine_.confirm_before_delete());
            refresh_settings_modal();
        });
        bind_click("btn-set-theme", [this](Rml::Event&) {
            cycle_theme();
            refresh_settings_modal();
        });
        bind_click("btn-set-renderer", [this](Rml::Event&) {
            const std::string cur(engine_.renderer_preference());
            const std::string next = (cur == "auto") ? "gpu" : (cur == "gpu" ? "software" : "auto");
            engine_.set_renderer_preference(next);
            refresh_statusbar();
            refresh_settings_modal();
        });

        // Grimoire Modal
        bind_click("btn-grimoire-close", [this](Rml::Event&) {
            engine_.grimoire_modal_close();
            refresh_grimoire_modal();
        });
        bind_click("btn-grimoire-create", [this](Rml::Event&) {
            if (auto* inp = doc_->GetElementById("grimoire-new-name")) {
                const Rml::String name = inp->GetAttribute<Rml::String>("value", "");
                const std::string err(engine_.create_grimoire_in_default(name));
                if (auto* fb = doc_->GetElementById("grimoire-feedback")) {
                    fb->SetInnerRML(err.empty() ? "Grimorio criado e ativado." : escape_rml(err));
                }
                if (err.empty()) {
                    inp->SetAttribute("value", "");
                    refresh_all();
                }
                refresh_grimoire_modal();
            }
        });

        // Sticker Modal
        bind_click("btn-sticker-close", [this](Rml::Event&) {
            engine_.sticker_modal_close();
            refresh_sticker_modal();
        });
        if (doc_) {
            if (auto* sinp = doc_->GetElementById("sticker-search-input")) {
                auto on_change = std::make_unique<LambdaListener>([this](Rml::Event&) {
                    refresh_sticker_grid_only();
                });
                sinp->AddEventListener(Rml::EventId::Change, on_change.get());
                static_listeners_.push_back(std::move(on_change));
            }
        }

        // Sync P2P Modal
        bind_click("btn-sync-close", [this](Rml::Event&) {
            engine_.sync_close();
            refresh_sync_modal();
        });
        bind_click("btn-sync-gen", [this](Rml::Event&) {
            engine_.sync_generate_room();
            refresh_sync_modal();
        });
        bind_click("btn-sync-join", [this](Rml::Event&) {
            if (auto* inp = doc_->GetElementById("sync-join-input")) {
                const Rml::String code = inp->GetAttribute<Rml::String>("value", "");
                engine_.sync_join_room(code, "Voce");
                refresh_sync_modal();
            }
        });
        bind_click("btn-sync-leave", [this](Rml::Event&) {
            engine_.sync_leave_room();
            refresh_sync_modal();
        });

        // Mobile Bottom Bar & Drawer
        bind_click("btn-mob-drawer", [this](Rml::Event&) { open_mobile_drawer(); });
        bind_click("btn-mob-drawer-close", [this](Rml::Event&) { close_mobile_drawer(); });
        bind_click("btn-mob-quick", [this](Rml::Event&) { open_quick("files"); });
        bind_click("btn-mob-graph", [this](Rml::Event&) {
            if (std::string(engine_.view_mode_str()) == "graph") {
                engine_.set_view_mode("document");
            } else {
                engine_.set_view_mode("graph");
            }
            mark_viewport_dirty();
            refresh_huds();
        });
        bind_click("btn-mob-sync", [this](Rml::Event&) { open_sync(); });
        bind_click("btn-mob-settings", [this](Rml::Event&) { open_settings(); });
    }

public:
    bool any_modal_open() const {
        return engine_.quick_is_open()
            || engine_.settings_is_open()
            || engine_.grimoire_modal_is_open()
            || engine_.sticker_modal_is_open()
            || engine_.sync_is_open()
            || !pending_delete_path_.empty();
    }

    bool is_membrane_edit_open() const {
        if (!doc_) {
            return false;
        }
        if (auto* bar = doc_->GetElementById("membrane-edit-bar")) {
            return bar->IsClassSet("open");
        }
        return false;
    }

    bool is_document_mode() const {
        return std::string(engine_.view_mode_str()) == "document";
    }

    void close_all_modals() {
        engine_.quick_close();
        engine_.settings_close();
        engine_.grimoire_modal_close();
        engine_.sticker_modal_close();
        engine_.sync_close();
        close_confirm_delete();
        close_context_menu();
        close_mobile_drawer();
        refresh_quick_modal();
        refresh_settings_modal();
        refresh_grimoire_modal();
        refresh_sticker_modal();
        refresh_sync_modal();
    }

    void open_quick(const std::string& mode) {
        close_all_modals();
        engine_.quick_open(mode);
        refresh_quick_modal();
        if (doc_) {
            if (auto* inp = doc_->GetElementById("quick-input")) {
                inp->SetAttribute("value", "");
                inp->Focus();
            }
        }
    }

    void quick_move_selection(int delta) {
        if (delta > 0) {
            engine_.quick_select_next();
        } else if (delta < 0) {
            engine_.quick_select_prev();
        }
        refresh_quick_list_only();
    }

    void quick_confirm() {
        const std::string act(engine_.quick_execute_selected());
        refresh_quick_modal();
        if (!act.empty()) {
            refresh_all();
            refresh_settings_modal();
            refresh_grimoire_modal();
            refresh_sticker_modal();
            refresh_sync_modal();
        }
    }

    void open_settings() {
        close_all_modals();
        engine_.settings_open();
        refresh_settings_modal();
    }

    void toggle_settings() {
        if (engine_.settings_is_open()) {
            engine_.settings_close();
            refresh_settings_modal();
        } else {
            open_settings();
        }
    }

    void open_grimoires() {
        close_all_modals();
        engine_.grimoire_modal_open();
        refresh_grimoire_modal();
    }

    void open_stickers() {
        close_all_modals();
        engine_.sticker_modal_open();
        refresh_sticker_modal();
        if (doc_) {
            if (auto* inp = doc_->GetElementById("sticker-search-input")) {
                inp->SetAttribute("value", "");
                inp->Focus();
            }
        }
    }

    void open_sync() {
        close_all_modals();
        engine_.sync_open();
        refresh_sync_modal();
    }

    void update_responsive_layout(int win_w) {
        last_win_w_ = win_w;
        if (!doc_) {
            return;
        }
        const bool is_mobile = (win_w > 0 && win_w <= 768) || engine_.settings_snapshot().compact_mode;
        if (auto* root = doc_->GetElementById("app-root")) {
            root->SetClass("mobile", is_mobile);
        }
    }

    void open_mobile_drawer() {
        if (!doc_) {
            return;
        }
        refresh_mobile_drawer();
        if (auto* drawer = doc_->GetElementById("mobile-drawer")) {
            drawer->SetClass("open", true);
        }
    }

    void close_mobile_drawer() {
        if (!doc_) {
            return;
        }
        if (auto* drawer = doc_->GetElementById("mobile-drawer")) {
            drawer->SetClass("open", false);
        }
    }

private:
    void open_context_menu(
        float mx,
        float my,
        const std::string& path,
        const std::string& name,
        const std::string& folder_prefix
    ) {
        if (!doc_) {
            return;
        }
        ctx_target_path_ = path;
        ctx_target_name_ = name;
        ctx_folder_prefix_ = folder_prefix;

        if (auto* del_el = doc_->GetElementById("ctx-delete")) {
            del_el->SetProperty("display", path.empty() ? "none" : "flex");
        }
        if (auto* menu = doc_->GetElementById("context-menu")) {
            const float max_x = std::max(8.0f, static_cast<float>(last_win_w_) - 232.0f);
            const float x = std::clamp(mx, 8.0f, max_x);
            const float y = std::max(8.0f, my);
            menu->SetProperty("left", std::to_string(static_cast<int>(x)) + "px");
            menu->SetProperty("top", std::to_string(static_cast<int>(y)) + "px");
            menu->SetClass("open", true);
        }
    }

    void close_context_menu() {
        if (!doc_) {
            return;
        }
        if (auto* menu = doc_->GetElementById("context-menu")) {
            menu->SetClass("open", false);
        }
    }

    void open_confirm_delete(const std::string& path, const std::string& name) {
        if (!doc_) {
            return;
        }
        pending_delete_path_ = path;
        dont_ask_again_ = false;
        if (auto* msg = doc_->GetElementById("confirm-delete-msg")) {
            msg->SetInnerRML("Tem certeza que deseja excluir \"" + escape_rml(name) + "\"?");
        }
        if (auto* chk = doc_->GetElementById("chk-dont-ask")) {
            chk->SetInnerRML("[ ] Nao perguntar novamente");
        }
        if (auto* modal = doc_->GetElementById("confirm-delete-modal")) {
            modal->SetClass("open", true);
        }
    }

    void close_confirm_delete() {
        if (!doc_) {
            return;
        }
        pending_delete_path_.clear();
        if (auto* modal = doc_->GetElementById("confirm-delete-modal")) {
            modal->SetClass("open", false);
        }
    }

    void refresh_quick_modal() {
        if (!doc_) {
            return;
        }
        if (auto* modal = doc_->GetElementById("quick-modal")) {
            modal->SetClass("open", engine_.quick_is_open());
        }
        if (auto* title = doc_->GetElementById("quick-title")) {
            const std::string m(engine_.quick_mode_str());
            title->SetInnerRML(m == "commands" ? "Paleta de Comandos (Ctrl+P)" : "Quick Switcher (Ctrl+O)");
        }
        if (engine_.quick_is_open()) {
            refresh_quick_list_only();
        }
    }

    void refresh_quick_list_only() {
        if (!doc_) {
            return;
        }
        auto* container = doc_->GetElementById("quick-list");
        if (!container) {
            return;
        }
        modal_listeners_.clear();
        const auto items = engine_.quick_items();
        std::string html;
        for (const auto& it : items) {
            const std::string id_str(it.id);
            const std::string cls = it.is_selected ? "modal-list-item surface selected border-line accent" : "modal-list-item surface";
            html += "<div class=\"" + cls + "\" data-quick-id=\"" + escape_rml(id_str) + "\">";
            html += "<span>" + escape_rml(std::string(it.icon)) + " " + escape_rml(std::string(it.title)) + "</span>";
            html += "<span class=\"text-muted\">" + escape_rml(std::string(it.subtitle)) + "</span>";
            html += "</div>";
        }
        container->SetInnerRML(html);
        for (int i = 0; i < container->GetNumChildren(); ++i) {
            auto* child = container->GetChild(i);
            const Rml::String qid = child->GetAttribute<Rml::String>("data-quick-id", "");
            auto listener = std::make_unique<LambdaListener>([this, qid](Rml::Event&) {
                engine_.quick_execute_item(qid);
                refresh_quick_modal();
                refresh_all();
                refresh_settings_modal();
                refresh_grimoire_modal();
                refresh_sticker_modal();
                refresh_sync_modal();
            });
            child->AddEventListener(Rml::EventId::Click, listener.get());
            modal_listeners_.push_back(std::move(listener));
        }
    }

    void refresh_settings_modal() {
        if (!doc_) {
            return;
        }
        const bool open = engine_.settings_is_open();
        if (auto* modal = doc_->GetElementById("settings-modal")) {
            modal->SetClass("open", open);
        }
        if (!open) {
            return;
        }
        const int tab = engine_.settings_active_tab();
        for (int i = 0; i < 4; ++i) {
            if (auto* el = doc_->GetElementById("btn-set-tab-" + std::to_string(i))) {
                el->SetClass("accent", i == tab);
                el->SetClass("text-secondary", i != tab);
            }
            if (auto* sec = doc_->GetElementById("set-sec-" + std::to_string(i))) {
                sec->SetClass("active", i == tab);
            }
        }
        const auto s = engine_.settings_snapshot();
        if (auto* el = doc_->GetElementById("set-font-val")) el->SetInnerRML(std::to_string(s.font_size));
        if (auto* el = doc_->GetElementById("set-tab-val")) el->SetInnerRML(std::to_string(s.tab_size));
        if (auto* el = doc_->GetElementById("btn-set-wrap")) el->SetInnerRML(s.line_wrapping ? "Ativada" : "Desativada");
        if (auto* el = doc_->GetElementById("btn-set-live")) el->SetInnerRML(s.default_live_preview ? "Ativado" : "Desativado");
        if (auto* el = doc_->GetElementById("btn-set-compact")) el->SetInnerRML(s.compact_mode ? "Ativado" : "Desativado");
        if (auto* el = doc_->GetElementById("btn-set-confirm-del")) el->SetInnerRML(s.confirm_before_delete ? "Ativada" : "Desativada");
        if (auto* el = doc_->GetElementById("btn-set-theme")) el->SetInnerRML(escape_rml(std::string(s.theme_name)));
        if (auto* el = doc_->GetElementById("btn-set-renderer")) el->SetInnerRML(escape_rml(std::string(s.renderer_mode)));
        if (auto* el = doc_->GetElementById("set-version")) el->SetInnerRML(escape_rml(std::string(s.version)));
    }

    void refresh_grimoire_modal() {
        if (!doc_) {
            return;
        }
        const bool open = engine_.grimoire_modal_is_open();
        if (auto* modal = doc_->GetElementById("grimoire-modal")) {
            modal->SetClass("open", open);
        }
        if (!open) {
            return;
        }
        auto* container = doc_->GetElementById("grimoire-list");
        if (!container) {
            return;
        }
        modal_listeners_.clear();
        const auto grimoires = engine_.list_grimoires();
        std::string html;
        for (const auto& g : grimoires) {
            const std::string cls = g.is_active ? "modal-list-item surface selected border-line accent" : "modal-list-item surface";
            html += "<div class=\"" + cls + "\" data-grim-path=\"" + escape_rml(std::string(g.path)) + "\">";
            html += "<span>" + escape_rml(std::string(g.name)) + (g.is_active ? " (ativo)" : "") + "</span>";
            html += "<span class=\"text-muted\">" + escape_rml(std::string(g.path)) + "</span>";
            html += "</div>";
        }
        container->SetInnerRML(html);
        for (int i = 0; i < container->GetNumChildren(); ++i) {
            auto* child = container->GetChild(i);
            const Rml::String path = child->GetAttribute<Rml::String>("data-grim-path", "");
            auto listener = std::make_unique<LambdaListener>([this, path](Rml::Event&) {
                if (engine_.switch_grimoire(path)) {
                    refresh_all();
                    refresh_grimoire_modal();
                }
            });
            child->AddEventListener(Rml::EventId::Click, listener.get());
            modal_listeners_.push_back(std::move(listener));
        }
    }

    void refresh_sticker_modal() {
        if (!doc_) {
            return;
        }
        const bool open = engine_.sticker_modal_is_open();
        if (auto* modal = doc_->GetElementById("sticker-modal")) {
            modal->SetClass("open", open);
        }
        if (!open) {
            return;
        }
        if (auto* cats_el = doc_->GetElementById("sticker-cats")) {
            sticker_cat_listeners_.clear();
            const auto cats = engine_.sticker_categories();
            std::string html = "<span class=\"hud-btn surface " + std::string(sticker_category_.empty() ? "accent" : "text-secondary") + "\" data-cat=\"\">Todas</span>";
            for (const auto& c : cats) {
                const std::string cs(c);
                const bool active = (cs == sticker_category_);
                html += "<span class=\"hud-btn surface " + std::string(active ? "accent" : "text-secondary") + "\" data-cat=\"" + escape_rml(cs) + "\">" + escape_rml(cs) + "</span>";
            }
            cats_el->SetInnerRML(html);
            for (int i = 0; i < cats_el->GetNumChildren(); ++i) {
                auto* ch = cats_el->GetChild(i);
                const Rml::String cat = ch->GetAttribute<Rml::String>("data-cat", "");
                auto listener = std::make_unique<LambdaListener>([this, cat](Rml::Event&) {
                    sticker_category_ = cat;
                    refresh_sticker_modal();
                });
                ch->AddEventListener(Rml::EventId::Click, listener.get());
                sticker_cat_listeners_.push_back(std::move(listener));
            }
        }
        refresh_sticker_grid_only();
    }

    void refresh_sticker_grid_only() {
        if (!doc_) {
            return;
        }
        auto* grid = doc_->GetElementById("sticker-grid");
        if (!grid) {
            return;
        }
        modal_listeners_.clear();
        std::string query;
        if (auto* sinp = doc_->GetElementById("sticker-search-input")) {
            query = sinp->GetAttribute<Rml::String>("value", "");
        }
        const auto items = engine_.sticker_search(query, sticker_category_);
        std::string html;
        for (const auto& s : items) {
            html += "<span class=\"sticker-cell surface\" title=\"" + escape_rml(std::string(s.name)) + "\" data-glyph=\"" + escape_rml(std::string(s.glyph)) + "\">" + escape_rml(std::string(s.glyph)) + "</span>";
        }
        grid->SetInnerRML(html);
        for (int i = 0; i < grid->GetNumChildren(); ++i) {
            auto* child = grid->GetChild(i);
            const Rml::String glyph = child->GetAttribute<Rml::String>("data-glyph", "");
            auto listener = std::make_unique<LambdaListener>([this, glyph](Rml::Event&) {
                if (engine_.sticker_insert(glyph)) {
                    refresh_sticker_modal();
                    mark_viewport_dirty();
                    refresh_statusbar();
                }
            });
            child->AddEventListener(Rml::EventId::Click, listener.get());
            modal_listeners_.push_back(std::move(listener));
        }
    }

    void refresh_sync_modal() {
        if (!doc_) {
            return;
        }
        const bool open = engine_.sync_is_open();
        if (auto* modal = doc_->GetElementById("sync-modal")) {
            modal->SetClass("open", open);
        }
        if (!open) {
            return;
        }
        const auto st = engine_.sync_status_info();
        if (auto* code = doc_->GetElementById("sync-room-code")) {
            code->SetInnerRML(st.room_code.empty() ? "---" : escape_rml(std::string(st.room_code)));
        }
        if (auto* msg = doc_->GetElementById("sync-status-msg")) {
            msg->SetInnerRML(escape_rml(std::string(st.status_message)));
        }
        if (auto* qr = dynamic_cast<gnosis_ui::CustomViewportElement*>(doc_->GetElementById("sync-qr-viewport"))) {
            qr->set_active_tab_id("__qr__");
            qr->mark_dirty();
        }
    }

    void refresh_mobile_drawer() {
        if (!doc_) {
            return;
        }
        auto* container = doc_->GetElementById("mobile-drawer-tree");
        if (!container) {
            return;
        }
        drawer_listeners_.clear();
        const auto items = engine_.visible_tree_items();
        std::string html;
        for (const auto& item : items) {
            const std::string path_str(item.path);
            const std::string name_str(item.name);
            html += "<div class=\"modal-list-item surface\" data-mob-path=\"" + escape_rml(path_str) + "\" data-mob-folder=\"" + std::string(item.is_folder ? "1" : "0") + "\">";
            html += "<span>" + std::string(item.is_folder ? "[D] " : "") + escape_rml(name_str) + "</span>";
            html += "</div>";
        }
        container->SetInnerRML(html);
        for (int i = 0; i < container->GetNumChildren(); ++i) {
            auto* child = container->GetChild(i);
            const Rml::String path = child->GetAttribute<Rml::String>("data-mob-path", "");
            const bool is_folder = child->GetAttribute<Rml::String>("data-mob-folder", "0") == "1";
            auto listener = std::make_unique<LambdaListener>([this, path, is_folder](Rml::Event&) {
                if (is_folder) {
                    engine_.toggle_folder(path);
                    refresh_mobile_drawer();
                    refresh_sidebar();
                } else {
                    engine_.open_note_tab(path);
                    close_mobile_drawer();
                    refresh_all();
                }
            });
            child->AddEventListener(Rml::EventId::Click, listener.get());
            drawer_listeners_.push_back(std::move(listener));
        }
    }

    gnosis::GnosisHost& engine_;
    Rml::ElementDocument* doc_;
    std::string asset_dir_;
    std::string renderer_label_;
    std::string static_sidebar_rcss_;
    std::string static_tabbar_rcss_;

    std::string ctx_target_path_;
    std::string ctx_target_name_;
    std::string ctx_folder_prefix_;
    std::string pending_delete_path_;
    std::string active_tab_id_;
    std::string sticker_category_;
    int last_win_w_ = 1280;
    bool dont_ask_again_ = false;

    std::vector<std::unique_ptr<LambdaListener>> static_listeners_;
    std::vector<std::unique_ptr<LambdaListener>> tree_listeners_;
    std::vector<std::unique_ptr<LambdaListener>> tab_listeners_;
    std::vector<std::unique_ptr<LambdaListener>> modal_listeners_;
    std::vector<std::unique_ptr<LambdaListener>> sticker_cat_listeners_;
    std::vector<std::unique_ptr<LambdaListener>> drawer_listeners_;
};

void load_default_fonts() {
#ifdef _WIN32
    Rml::LoadFontFace("C:/Windows/Fonts/segoeui.ttf");
    Rml::LoadFontFace("C:/Windows/Fonts/segoeuib.ttf");
    Rml::LoadFontFace("C:/Windows/Fonts/arial.ttf", true);
    Rml::LoadFontFace("C:/Windows/Fonts/seguiemj.ttf", true);
#else
    Rml::LoadFontFace("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf");
    Rml::LoadFontFace("/usr/share/fonts/TTF/DejaVuSans.ttf");
#endif
}

std::string resolve_requested_renderer(int argc, char* argv[], const gnosis::GnosisHost& engine) {
    for (int i = 1; i < argc; ++i) {
        std::string arg(argv[i]);
        if (arg == "--software") {
            return "software";
        }
        if (arg == "--gpu") {
            return "gpu";
        }
    }
    if (const char* env_val = SDL_GetEnvironmentVariable(SDL_GetEnvironment(), "GNOSIS_RENDERER")) {
        return std::string(env_val);
    }
    return std::string(engine.renderer_preference());
}

bool test_renderer_texture_support(SDL_Renderer* renderer) {
    if (!renderer) {
        return false;
    }

    constexpr int kTexSize = 512;
    std::vector<uint8_t> pixels(kTexSize * kTexSize * 4, 0);
    for (int y = 0; y < kTexSize; ++y) {
        for (int x = 0; x < kTexSize / 2; ++x) {
            const size_t idx = static_cast<size_t>((y * kTexSize + x) * 4);
            pixels[idx + 0] = 255;
            pixels[idx + 1] = 0;
            pixels[idx + 2] = 0;
            pixels[idx + 3] = 255;
        }
    }

    SDL_Surface* surf = SDL_CreateSurfaceFrom(kTexSize, kTexSize, SDL_PIXELFORMAT_RGBA32, pixels.data(), kTexSize * 4);
    if (!surf) {
        return false;
    }

    SDL_Texture* tex = SDL_CreateTextureFromSurface(renderer, surf);
    SDL_DestroySurface(surf);
    if (!tex) {
        return false;
    }

    if (!SDL_SetTextureBlendMode(tex, SDL_BLENDMODE_BLEND_PREMULTIPLIED) &&
        !SDL_SetTextureBlendMode(tex, SDL_BLENDMODE_BLEND)) {
        SDL_DestroyTexture(tex);
        return false;
    }

    SDL_SetRenderTarget(renderer, nullptr);
    SDL_SetRenderDrawColor(renderer, 0, 0, 0, 255);
    SDL_RenderClear(renderer);

    const SDL_FColor white{1.0f, 1.0f, 1.0f, 1.0f};
    const SDL_Vertex verts[4] = {
        {{0.0f, 0.0f}, white, {0.0f, 0.0f}},
        {{64.0f, 0.0f}, white, {1.0f, 0.0f}},
        {{64.0f, 64.0f}, white, {1.0f, 1.0f}},
        {{0.0f, 64.0f}, white, {0.0f, 1.0f}},
    };
    const int indices[6] = {0, 1, 2, 0, 2, 3};
    if (!SDL_RenderGeometry(renderer, tex, verts, 4, indices, 6)) {
        SDL_DestroyTexture(tex);
        return false;
    }
    SDL_FlushRenderer(renderer);

    const SDL_Rect sample_rect{0, 0, 64, 64};
    SDL_Surface* readback = SDL_RenderReadPixels(renderer, &sample_rect);
    SDL_DestroyTexture(tex);

    if (!readback) {
        return false;
    }
    if (readback->format != SDL_PIXELFORMAT_RGBA32) {
        SDL_Surface* conv = SDL_ConvertSurface(readback, SDL_PIXELFORMAT_RGBA32);
        SDL_DestroySurface(readback);
        readback = conv;
        if (!readback) {
            return false;
        }
    }
    const auto* px = static_cast<const uint8_t*>(readback->pixels);
    const size_t pitch = static_cast<size_t>(readback->pitch);
    const uint8_t* left_px = px + 16 * pitch + 16 * 4;
    const uint8_t* right_px = px + 16 * pitch + 48 * 4;
    const bool left_red = (left_px[0] > 200 && left_px[1] < 32 && left_px[2] < 32);
    const bool right_black = (right_px[0] < 32 && right_px[1] < 32 && right_px[2] < 32);
    std::cerr << "[Gnosis] Smoke test (" << (SDL_GetRendererName(renderer) ? SDL_GetRendererName(renderer) : "?")
              << "): left=(" << int(left_px[0]) << "," << int(left_px[1]) << "," << int(left_px[2]) << ")"
              << " right=(" << int(right_px[0]) << "," << int(right_px[1]) << "," << int(right_px[2]) << ")\n";
    SDL_DestroySurface(readback);
    return left_red && right_black;
}

SDL_Renderer* create_resilient_renderer(SDL_Window* window, const std::string& pref) {
    if (pref == "software") {
        return SDL_CreateRenderer(window, "software");
    }
    SDL_Renderer* renderer = SDL_CreateRenderer(window, nullptr);
    if (pref == "gpu") {
        return renderer;
    }
    if (!renderer || !test_renderer_texture_support(renderer)) {
        const char* failed_drv = renderer ? SDL_GetRendererName(renderer) : "none";
        std::cerr << "[Gnosis] Backend GPU (" << (failed_drv ? failed_drv : "none")
                  << ") falhou no teste de textura RGBA32; tentando OpenGL...\n";
        if (renderer) {
            SDL_DestroyRenderer(renderer);
        }
        renderer = SDL_CreateRenderer(window, "opengl");
        if (!renderer || !test_renderer_texture_support(renderer)) {
            std::cerr << "[Gnosis] OpenGL indisponivel ou falhou no teste de textura; ativando fallback Software (CPU)...\n";
            if (renderer) {
                SDL_DestroyRenderer(renderer);
            }
            renderer = SDL_CreateRenderer(window, "software");
        }
    }
    return renderer;
}

} // namespace

int main(int argc, char* argv[]) {
    auto engine = gnosis::create_engine("");
    const std::string vault_name(engine->vault_name());
    const std::string renderer_pref = resolve_requested_renderer(argc, argv, *engine);
    const std::string asset_dir = resolve_asset_dir();

    // Modo headless para validacao de Shell, Abas, CustomViewport e DocumentEditor em CI
    if (SDL_GetEnvironmentVariable(SDL_GetEnvironment(), "GNOSIS_HEADLESS") != nullptr) {
        const size_t initial_tabs = engine->list_tabs().size();
        const size_t initial_tree = engine->visible_tree_items().size();
        engine->toggle_sidebar();
        const bool collapsed = !engine->is_sidebar_open();
        engine->toggle_sidebar();
        const bool split_on = engine->toggle_split_view();
        const std::string rml = read_text_file(asset_dir + "/app.rml");

        rust::Vec<std::uint8_t> rgba;
        const std::string tab_id = initial_tabs > 0 ? std::string(engine->list_tabs()[0].id) : "";
        const bool rendered_doc = engine->render_software_viewport(tab_id, 640, 360, 0.016f, rgba);
        engine->toggle_editor_mode();
        const bool source_on = engine->is_source_mode();
        engine->toggle_editor_mode();

        engine->set_view_mode("graph");
        rust::Vec<std::uint8_t> graph_rgba;
        const bool rendered_graph = engine->render_software_viewport(tab_id, 640, 360, 0.016f, graph_rgba);

        engine->set_view_mode("membrane");
        engine->canvas_add_text_card();
        rust::Vec<std::uint8_t> mem_rgba;
        const bool rendered_mem = engine->render_software_viewport(tab_id, 640, 360, 0.016f, mem_rgba);
        engine->set_view_mode("document");

        // Fase 26: Validacao headless dos modais, QR RGBA8 e Touch
        engine->quick_open("files");
        const size_t quick_cnt = engine->quick_items().size();
        engine->quick_close();

        engine->settings_open();
        const uint32_t new_font = engine->settings_adjust_font_size(1);
        engine->settings_close();

        engine->sticker_modal_open();
        const size_t sticker_cnt = engine->sticker_search("", "").size();
        engine->sticker_modal_close();

        engine->sync_open();
        const std::string room_code(engine->sync_generate_room());
        rust::Vec<std::uint8_t> qr_rgba;
        const bool rendered_qr = engine->render_software_viewport("__qr__", 160, 160, 0.016f, qr_rgba);
        engine->sync_close();

        const bool touch_ok = engine->send_touch_event(0, 1, 100.0f, 100.0f)
                           && engine->send_touch_event(1, 1, 120.0f, 110.0f)
                           && engine->send_touch_event(2, 1, 120.0f, 110.0f);

        std::cout << "[Gnosis C++ Shell] Vault: " << vault_name
                  << " | Tabs: " << initial_tabs
                  << " | Tree items: " << initial_tree << "\n";
        std::cout << "[Gnosis C++ Shell] Sidebar toggle: " << (collapsed ? "ok" : "fail")
                  << " | SplitView: " << (split_on ? "on" : "off")
                  << " | app.rml: " << rml.size() << " bytes\n";
        std::cout << "[Gnosis C++ Viewport] Doc: " << (rendered_doc ? rgba.size() : 0)
                  << " | Graph: " << (rendered_graph ? graph_rgba.size() : 0)
                  << " | Membrane: " << (rendered_mem ? mem_rgba.size() : 0)
                  << " | Ctrl+E: " << (source_on ? "ok" : "fail") << "\n";
        std::cout << "[Gnosis C++ Modals] Quick: " << quick_cnt
                  << " | Font: " << new_font
                  << " | Stickers: " << sticker_cnt
                  << " | Room: " << room_code
                  << " | QR: " << (rendered_qr ? qr_rgba.size() : 0)
                  << " | Touch: " << (touch_ok ? "ok" : "fail") << "\n";
        return (!rml.empty() && initial_tabs > 0 && initial_tree > 0 && rendered_doc && rendered_graph && rendered_mem && source_on && quick_cnt > 0 && sticker_cnt > 0 && rendered_qr && touch_ok) ? 0 : 1;
    }

    if (!SDL_Init(SDL_INIT_VIDEO)) {
        std::cerr << "Falha ao inicializar SDL3: " << SDL_GetError() << "\n";
        return 1;
    }

    int initial_w = 1280;
    int initial_h = 800;
    SDL_Rect usable_bounds{};
    if (const SDL_DisplayID primary_display = SDL_GetPrimaryDisplay()) {
        if (SDL_GetDisplayUsableBounds(primary_display, &usable_bounds)) {
            if (usable_bounds.w > 0 && usable_bounds.h > 0) {
                initial_w = std::min(initial_w, std::max(640, usable_bounds.w - 32));
                initial_h = std::min(initial_h, std::max(480, usable_bounds.h - 48));
            }
        }
    }

    const std::string window_title = "Gnosis — " + vault_name;
    SDL_Window* window = SDL_CreateWindow(
        window_title.c_str(),
        initial_w,
        initial_h,
        SDL_WINDOW_RESIZABLE | SDL_WINDOW_HIGH_PIXEL_DENSITY
    );
    if (!window) {
        SDL_Quit();
        return 1;
    }

    SDL_Renderer* renderer = create_resilient_renderer(window, renderer_pref);
    if (!renderer) {
        SDL_DestroyWindow(window);
        SDL_Quit();
        return 1;
    }

    const char* active_drv = SDL_GetRendererName(renderer);
    const std::string renderer_label = active_drv ? std::string(active_drv) : "unknown";

    SystemInterface_SDL system_interface;
    system_interface.SetWindow(window);
    RenderInterface_SDL render_interface(renderer);

    Rml::SetSystemInterface(&system_interface);
    Rml::SetRenderInterface(&render_interface);
    Rml::Initialise();
    load_default_fonts();

    gnosis_ui::CustomViewportElement::set_shared_host(&(*engine));
    gnosis_ui::CustomViewportInstancer viewport_instancer;
    Rml::Factory::RegisterElementInstancer("gnosis-viewport", &viewport_instancer);

    int win_w = 1280;
    int win_h = 800;
    SDL_GetWindowSizeInPixels(window, &win_w, &win_h);
    Rml::Context* context = Rml::CreateContext("main", Rml::Vector2i(win_w, win_h));
    if (!context) {
        Rml::Shutdown();
        SDL_DestroyRenderer(renderer);
        SDL_DestroyWindow(window);
        SDL_Quit();
        return 1;
    }

    Rml::ElementDocument* doc = context->LoadDocument(asset_dir + "/app.rml");
    std::unique_ptr<GnosisShell> shell;
    if (doc) {
        shell = std::make_unique<GnosisShell>(*engine, doc, asset_dir, renderer_label);
        shell->update_responsive_layout(win_w);
        doc->Show();
    }

    SDL_StartTextInput(window);

    bool running = true;
    SDL_Event event;
    while (running) {
        while (SDL_PollEvent(&event)) {
            if (event.type == SDL_EVENT_QUIT) {
                running = false;
                break;
            }
            if (event.type == SDL_EVENT_WINDOW_RESIZED && shell) {
                SDL_GetWindowSizeInPixels(window, &win_w, &win_h);
                context->SetDimensions(Rml::Vector2i(win_w, win_h));
                shell->update_responsive_layout(win_w);
            }
            if ((event.type == SDL_EVENT_FINGER_DOWN || event.type == SDL_EVENT_FINGER_MOTION || event.type == SDL_EVENT_FINGER_UP) && shell) {
                const uint8_t kind = (event.type == SDL_EVENT_FINGER_DOWN) ? 0 : (event.type == SDL_EVENT_FINGER_MOTION ? 1 : 2);
                const float fx = event.tfinger.x * static_cast<float>(win_w);
                const float fy = event.tfinger.y * static_cast<float>(win_h);
                if (engine->send_touch_event(kind, static_cast<uint64_t>(event.tfinger.fingerID), fx, fy)) {
                    shell->mark_viewport_dirty();
                }
                continue;
            }
            if (event.type == SDL_EVENT_TEXT_INPUT && shell && !shell->any_modal_open() && !shell->is_membrane_edit_open() && shell->is_document_mode()) {
                if (engine->send_viewport_text(shell->active_tab_id(), event.text.text)) {
                    shell->mark_viewport_dirty();
                    shell->refresh_statusbar();
                }
                continue;
            }
            if (event.type == SDL_EVENT_KEY_DOWN && shell) {
                const bool ctrl = (event.key.mod & SDL_KMOD_CTRL) != 0;
                const bool shift = (event.key.mod & SDL_KMOD_SHIFT) != 0;
                const bool alt = (event.key.mod & SDL_KMOD_ALT) != 0;
                if (event.key.key == SDLK_ESCAPE && shell->any_modal_open()) {
                    shell->close_all_modals();
                    continue;
                }
                if (ctrl && event.key.key == SDLK_O) {
                    shell->open_quick("files");
                    continue;
                }
                if (ctrl && event.key.key == SDLK_P) {
                    shell->open_quick("commands");
                    continue;
                }
                if (ctrl && event.key.key == SDLK_COMMA) {
                    shell->toggle_settings();
                    continue;
                }
                if (ctrl && shift && event.key.key == SDLK_E) {
                    shell->open_stickers();
                    continue;
                }
                if (ctrl && shift && event.key.key == SDLK_T) {
                    shell->cycle_theme();
                    continue;
                }
                if (ctrl && event.key.key == SDLK_E) {
                    shell->toggle_editor_mode();
                    continue;
                }
                if (engine->quick_is_open()) {
                    if (event.key.key == SDLK_DOWN) {
                        shell->quick_move_selection(1);
                        continue;
                    }
                    if (event.key.key == SDLK_UP) {
                        shell->quick_move_selection(-1);
                        continue;
                    }
                    if (event.key.key == SDLK_RETURN || event.key.key == SDLK_KP_ENTER) {
                        shell->quick_confirm();
                        continue;
                    }
                }
                if (shell->is_membrane_edit_open()) {
                    if (event.key.key == SDLK_RETURN || event.key.key == SDLK_KP_ENTER) {
                        if (auto* inp = doc->GetElementById("membrane-edit-input")) {
                            const Rml::String val = inp->GetAttribute<Rml::String>("value", "");
                            engine->canvas_update_selected_text(val);
                        }
                        if (auto* bar = doc->GetElementById("membrane-edit-bar")) {
                            bar->SetClass("open", false);
                        }
                        shell->mark_viewport_dirty();
                        continue;
                    }
                    if (event.key.key == SDLK_ESCAPE) {
                        if (auto* bar = doc->GetElementById("membrane-edit-bar")) {
                            bar->SetClass("open", false);
                        }
                        continue;
                    }
                    RmlSDL::InputEventHandler(context, window, event);
                    continue;
                }
                if (shell->any_modal_open()) {
                    RmlSDL::InputEventHandler(context, window, event);
                    continue;
                }
                if (!shell->is_document_mode()) {
                    RmlSDL::InputEventHandler(context, window, event);
                    continue;
                }
                if (ctrl && event.key.key == SDLK_V) {
                    if (char* clip = SDL_GetClipboardText()) {
                        if (engine->send_viewport_text(shell->active_tab_id(), clip)) {
                            shell->mark_viewport_dirty();
                            shell->refresh_statusbar();
                        }
                        SDL_free(clip);
                    }
                    continue;
                }

                uint32_t mapped_key = 0;
                switch (event.key.key) {
                    case SDLK_BACKSPACE: mapped_key = 8; break;
                    case SDLK_TAB: mapped_key = 9; break;
                    case SDLK_RETURN:
                    case SDLK_KP_ENTER: mapped_key = 13; break;
                    case SDLK_DELETE: mapped_key = 127; break;
                    case SDLK_UP: mapped_key = 0xF700; break;
                    case SDLK_DOWN: mapped_key = 0xF701; break;
                    case SDLK_LEFT: mapped_key = 0xF702; break;
                    case SDLK_RIGHT: mapped_key = 0xF703; break;
                    case SDLK_HOME: mapped_key = 0xF729; break;
                    case SDLK_END: mapped_key = 0xF72B; break;
                    default:
                        if (ctrl && event.key.key >= SDLK_A && event.key.key <= SDLK_Z) {
                            mapped_key = static_cast<uint32_t>('a' + (event.key.key - SDLK_A));
                        }
                        break;
                }

                if (mapped_key != 0) {
                    uint8_t mods = 0;
                    if (shift) mods |= 1;
                    if (ctrl) mods |= 2;
                    if (alt) mods |= 4;
                    if (engine->send_viewport_input(
                            shell->active_tab_id(),
                            gnosis::ViewportInput{4, 0.0f, 0.0f, 0.0f, 0.0f, mapped_key, mods}
                        )) {
                        const std::string clip_out(engine->take_clipboard_out());
                        if (!clip_out.empty()) {
                            SDL_SetClipboardText(clip_out.c_str());
                        }
                        shell->mark_viewport_dirty();
                        shell->refresh_statusbar();
                    }
                    continue;
                }
            }
            if (!RmlSDL::InputEventHandler(context, window, event)) {
                if (event.type == SDL_EVENT_KEY_DOWN && event.key.key == SDLK_ESCAPE) {
                    running = false;
                }
            }
        }

        if (shell) {
            shell->tick_physics();
        }
        context->Update();

        SDL_SetRenderDrawColor(renderer, 17, 17, 22, 255);
        SDL_RenderClear(renderer);
        render_interface.BeginFrame();
        context->Render();
        render_interface.EndFrame();
        SDL_RenderPresent(renderer);
    }

    shell.reset();
    Rml::Shutdown();
    SDL_DestroyRenderer(renderer);
    SDL_DestroyWindow(window);
    SDL_Quit();
    return 0;
}
