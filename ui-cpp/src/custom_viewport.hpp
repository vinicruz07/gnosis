#pragma once

#include <RmlUi/Core/Element.h>
#include <RmlUi/Core/ElementInstancer.h>
#include <RmlUi/Core/RenderInterface.h>
#include <RmlUi/Core/Vertex.h>
#include "gnosis-ffi/src/lib.rs.h"

#include <array>
#include <cstdint>
#include <string>

namespace gnosis_ui {

class CustomViewportElement final : public Rml::Element {
public:
    explicit CustomViewportElement(const Rml::String& tag);
    ~CustomViewportElement() override;

    static void set_shared_host(gnosis::GnosisHost* host);

    void set_active_tab_id(const std::string& tab_id);
    void mark_dirty();

    void OnRender() override;
    void ProcessDefaultAction(Rml::Event& event) override;

private:
    void release_gpu_resources();

    static gnosis::GnosisHost* shared_host_;

    std::string active_tab_id_;
    rust::Vec<std::uint8_t> rgba_buf_;
    std::array<Rml::Vertex, 4> verts_{};
    std::array<int, 6> indices_{{0, 1, 2, 0, 2, 3}};
    Rml::TextureHandle texture_ = 0;
    Rml::CompiledGeometryHandle quad_geom_ = 0;
    uint32_t tex_w_ = 0;
    uint32_t tex_h_ = 0;
    bool dirty_ = true;
    bool dragging_ = false;
};

class CustomViewportInstancer final : public Rml::ElementInstancer {
public:
    Rml::ElementPtr InstanceElement(
        Rml::Element* parent,
        const Rml::String& tag,
        const Rml::XMLAttributes& attributes
    ) override;

    void ReleaseElement(Rml::Element* element) override;
};

} // namespace gnosis_ui
