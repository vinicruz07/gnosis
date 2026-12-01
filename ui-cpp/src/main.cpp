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
    return R"(
body {
    font-family: Segoe UI, Arial, sans-serif;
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
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    overflow-y: auto;
}
.surface {
    padding: 12px;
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
        refresh_statusbar();
    }

    void refresh_all() {
        refresh_sidebar();
        refresh_tabs();
        refresh_statusbar();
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

        // Fecha menu de contexto ao clicar em qualquer outro lugar do app
        bind_click("app-root", [this](Rml::Event&) {
            close_context_menu();
        });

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
    }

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

        if (auto* menu = doc_->GetElementById("context-menu")) {
            const float x = std::max(8.0f, mx);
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
    bool dont_ask_again_ = false;

    std::vector<std::unique_ptr<LambdaListener>> static_listeners_;
    std::vector<std::unique_ptr<LambdaListener>> tree_listeners_;
    std::vector<std::unique_ptr<LambdaListener>> tab_listeners_;
};

void load_default_fonts() {
#ifdef _WIN32
    Rml::LoadFontFace("C:/Windows/Fonts/segoeui.ttf");
    Rml::LoadFontFace("C:/Windows/Fonts/segoeuib.ttf");
    Rml::LoadFontFace("C:/Windows/Fonts/arial.ttf");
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

SDL_Renderer* create_resilient_renderer(SDL_Window* window, const std::string& pref) {
    if (pref == "software") {
        return SDL_CreateRenderer(window, "software");
    }
    SDL_Renderer* renderer = SDL_CreateRenderer(window, nullptr);
    if (!renderer && pref != "gpu") {
        std::cerr << "[Gnosis] GPU indisponivel, ativando fallback Software (CPU)...\n";
        renderer = SDL_CreateRenderer(window, "software");
    }
    return renderer;
}

} // namespace

int main(int argc, char* argv[]) {
    auto engine = gnosis::create_engine("");
    const std::string vault_name(engine->vault_name());
    const std::string renderer_pref = resolve_requested_renderer(argc, argv, *engine);
    const std::string asset_dir = resolve_asset_dir();

    // Modo headless para validacao de Shell, Abas, Contexto e RCSS em CI
    if (SDL_GetEnvironmentVariable(SDL_GetEnvironment(), "GNOSIS_HEADLESS") != nullptr) {
        const size_t initial_tabs = engine->list_tabs().size();
        const size_t initial_tree = engine->visible_tree_items().size();
        engine->toggle_sidebar();
        const bool collapsed = !engine->is_sidebar_open();
        engine->toggle_sidebar();
        const bool split_on = engine->toggle_split_view();
        const std::string rml = read_text_file(asset_dir + "/app.rml");

        std::cout << "[Gnosis C++ Shell] Vault: " << vault_name
                  << " | Tabs: " << initial_tabs
                  << " | Tree items: " << initial_tree << "\n";
        std::cout << "[Gnosis C++ Shell] Sidebar toggle: " << (collapsed ? "ok" : "fail")
                  << " | SplitView: " << (split_on ? "on" : "off")
                  << " | app.rml: " << rml.size() << " bytes\n";
        return (!rml.empty() && initial_tabs > 0 && initial_tree > 0) ? 0 : 1;
    }

    if (!SDL_Init(SDL_INIT_VIDEO)) {
        std::cerr << "Falha ao inicializar SDL3: " << SDL_GetError() << "\n";
        return 1;
    }

    const std::string window_title = "Gnosis — " + vault_name;
    SDL_Window* window = SDL_CreateWindow(
        window_title.c_str(),
        1280,
        800,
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
        doc->Show();
    }

    bool running = true;
    SDL_Event event;
    while (running) {
        while (SDL_PollEvent(&event)) {
            if (event.type == SDL_EVENT_QUIT) {
                running = false;
                break;
            }
            if (event.type == SDL_EVENT_KEY_DOWN) {
                const bool ctrl = (event.key.mod & SDL_KMOD_CTRL) != 0;
                const bool shift = (event.key.mod & SDL_KMOD_SHIFT) != 0;
                if (ctrl && shift && event.key.key == SDLK_T && shell) {
                    shell->cycle_theme();
                    continue;
                }
            }
            if (!RmlSDL::InputEventHandler(context, window, event)) {
                if (event.type == SDL_EVENT_KEY_DOWN && event.key.key == SDLK_ESCAPE) {
                    running = false;
                }
            }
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
