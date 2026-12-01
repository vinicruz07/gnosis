#include "custom_viewport.hpp"

#include <RmlUi/Core/Core.h>
#include <RmlUi/Core/Event.h>
#include <RmlUi/Core/Geometry.h>

#include <algorithm>
#include <array>

namespace gnosis_ui {

gnosis::GnosisHost* CustomViewportElement::shared_host_ = nullptr;

void CustomViewportElement::set_shared_host(gnosis::GnosisHost* host) {
    shared_host_ = host;
}

CustomViewportElement::CustomViewportElement(const Rml::String& tag) : Rml::Element(tag) {
    SetProperty("display", "block");
}

CustomViewportElement::~CustomViewportElement() {
    release_gpu_resources();
}

void CustomViewportElement::set_active_tab_id(const std::string& tab_id) {
    if (active_tab_id_ != tab_id) {
        active_tab_id_ = tab_id;
        dirty_ = true;
    }
}

void CustomViewportElement::mark_dirty() {
    dirty_ = true;
}

void CustomViewportElement::release_gpu_resources() {
    if (auto* ri = Rml::GetRenderInterface()) {
        if (quad_geom_) {
            ri->ReleaseGeometry(quad_geom_);
            quad_geom_ = 0;
        }
        if (texture_) {
            ri->ReleaseTexture(texture_);
            texture_ = 0;
        }
    }
}

void CustomViewportElement::OnRender() {
    if (!shared_host_) {
        return;
    }

    const Rml::Vector2f size = GetBox().GetSize(Rml::BoxArea::Content);
    const uint32_t w = static_cast<uint32_t>(std::max(1.0f, size.x));
    const uint32_t h = static_cast<uint32_t>(std::max(1.0f, size.y));

    auto* ri = Rml::GetRenderInterface();
    if (!ri) {
        return;
    }

    if (dirty_ || w != tex_w_ || h != tex_h_ || !texture_) {
        if (shared_host_->render_software_viewport(active_tab_id_, w, h, 0.016f, rgba_buf_)) {
            if (texture_) {
                ri->ReleaseTexture(texture_);
                texture_ = 0;
            }
            texture_ = ri->GenerateTexture(
                Rml::Span<const Rml::byte>(rgba_buf_.data(), rgba_buf_.size()),
                Rml::Vector2i(static_cast<int>(w), static_cast<int>(h))
            );
            if (quad_geom_) {
                ri->ReleaseGeometry(quad_geom_);
                quad_geom_ = 0;
            }
            tex_w_ = w;
            tex_h_ = h;
        }
        dirty_ = false;
    }

    if (!texture_) {
        return;
    }

    if (!quad_geom_) {
        const float fw = static_cast<float>(tex_w_);
        const float fh = static_cast<float>(tex_h_);
        const Rml::ColourbPremultiplied white(255, 255, 255, 255);
        std::array<Rml::Vertex, 4> verts = {{
            {{0.0f, 0.0f}, white, {0.0f, 0.0f}},
            {{fw, 0.0f}, white, {1.0f, 0.0f}},
            {{fw, fh}, white, {1.0f, 1.0f}},
            {{0.0f, fh}, white, {0.0f, 1.0f}},
        }};
        std::array<int, 6> indices = {{0, 1, 2, 0, 2, 3}};
        quad_geom_ = ri->CompileGeometry(
            Rml::Span<const Rml::Vertex>(verts.data(), verts.size()),
            Rml::Span<const int>(indices.data(), indices.size())
        );
    }

    if (quad_geom_) {
        const Rml::Vector2f offset = GetAbsoluteOffset(Rml::BoxArea::Content);
        ri->RenderGeometry(quad_geom_, offset, texture_);
    }
}

void CustomViewportElement::ProcessDefaultAction(Rml::Event& event) {
    Rml::Element::ProcessDefaultAction(event);
    if (!shared_host_) {
        return;
    }

    const Rml::Vector2f offset = GetAbsoluteOffset(Rml::BoxArea::Content);
    const float local_x = event.GetParameter<float>("mouse_x", 0.0f) - offset.x;
    const float local_y = event.GetParameter<float>("mouse_y", 0.0f) - offset.y;

    uint8_t mods = 0;
    if (event.GetParameter<int>("shift_key", 0) != 0) mods |= 1;
    if (event.GetParameter<int>("ctrl_key", 0) != 0) mods |= 2;
    if (event.GetParameter<int>("alt_key", 0) != 0) mods |= 4;

    if (event == Rml::EventId::Mousedown) {
        const int button = event.GetParameter<int>("button", 0);
        if (button == 0) {
            dragging_ = true;
            Focus();
            shared_host_->send_viewport_input(
                active_tab_id_,
                gnosis::ViewportInput{1, local_x, local_y, 0.0f, 0.0f, 0, mods}
            );
            dirty_ = true;
        }
    } else if (event == Rml::EventId::Mouseup) {
        if (dragging_) {
            dragging_ = false;
            shared_host_->send_viewport_input(
                active_tab_id_,
                gnosis::ViewportInput{2, local_x, local_y, 0.0f, 0.0f, 0, mods}
            );
            dirty_ = true;
        }
    } else if (event == Rml::EventId::Mousemove) {
        if (dragging_) {
            shared_host_->send_viewport_input(
                active_tab_id_,
                gnosis::ViewportInput{0, local_x, local_y, 0.0f, 0.0f, 0, mods}
            );
            dirty_ = true;
        }
    } else if (event == Rml::EventId::Mousescroll) {
        const float wheel_y = event.GetParameter<float>("wheel_delta_y", 0.0f);
        shared_host_->send_viewport_input(
            active_tab_id_,
            gnosis::ViewportInput{3, local_x, local_y, 0.0f, -wheel_y, 0, mods}
        );
        dirty_ = true;
    }
}

Rml::ElementPtr CustomViewportInstancer::InstanceElement(
    Rml::Element* /*parent*/,
    const Rml::String& tag,
    const Rml::XMLAttributes& /*attributes*/
) {
    return Rml::ElementPtr(new CustomViewportElement(tag));
}

void CustomViewportInstancer::ReleaseElement(Rml::Element* element) {
    delete element;
}

} // namespace gnosis_ui
