// Adaptacao de RmlUi_Renderer_SDL.cpp para SDL3 sem dependencia externa de SDL3_image.
#include "RmlUi_Renderer_SDL.h"
#include <RmlUi/Core/Core.h>
#include <RmlUi/Core/FileInterface.h>
#include <RmlUi/Core/Types.h>

RenderInterface_SDL::RenderInterface_SDL(SDL_Renderer* renderer) : renderer(renderer)
{
    // SDL_BLENDMODE_BLEND_PREMULTIPLIED tem suporte nativo no renderer software e em backends GPU legados.
    blend_mode = SDL_BLENDMODE_BLEND_PREMULTIPLIED;
}

void RenderInterface_SDL::BeginFrame()
{
    SDL_SetRenderViewport(renderer, nullptr);
    SDL_SetRenderDrawColor(renderer, 0, 0, 0, 255);
    SDL_RenderClear(renderer);
    SDL_SetRenderDrawBlendMode(renderer, blend_mode);
}

void RenderInterface_SDL::EndFrame() {}

Rml::CompiledGeometryHandle RenderInterface_SDL::CompileGeometry(
    Rml::Span<const Rml::Vertex> vertices,
    Rml::Span<const int> indices
)
{
    GeometryView* data = new GeometryView{vertices, indices};
    return reinterpret_cast<Rml::CompiledGeometryHandle>(data);
}

void RenderInterface_SDL::ReleaseGeometry(Rml::CompiledGeometryHandle geometry)
{
    delete reinterpret_cast<GeometryView*>(geometry);
}

void RenderInterface_SDL::RenderGeometry(
    Rml::CompiledGeometryHandle handle,
    Rml::Vector2f translation,
    Rml::TextureHandle texture
)
{
    const GeometryView* geometry = reinterpret_cast<GeometryView*>(handle);
    const Rml::Vertex* vertices = geometry->vertices.data();
    const size_t num_vertices = geometry->vertices.size();
    const int* indices = geometry->indices.data();
    const size_t num_indices = geometry->indices.size();

    Rml::UniquePtr<SDL_Vertex[]> sdl_vertices{new SDL_Vertex[num_vertices]};
    for (size_t i = 0; i < num_vertices; i++)
    {
        sdl_vertices[i].position = {
            vertices[i].position.x + translation.x,
            vertices[i].position.y + translation.y
        };
        sdl_vertices[i].tex_coord = {vertices[i].tex_coord.x, vertices[i].tex_coord.y};

        const auto& color = vertices[i].colour;
        sdl_vertices[i].color = {
            color.red / 255.f,
            color.green / 255.f,
            color.blue / 255.f,
            color.alpha / 255.f
        };
    }

    SDL_Texture* sdl_texture = reinterpret_cast<SDL_Texture*>(texture);
    SDL_RenderGeometry(renderer, sdl_texture, sdl_vertices.get(), (int)num_vertices, indices, (int)num_indices);
}

void RenderInterface_SDL::EnableScissorRegion(bool enable)
{
    if (enable)
        SDL_SetRenderClipRect(renderer, &rect_scissor);
    else
        SDL_SetRenderClipRect(renderer, nullptr);

    scissor_region_enabled = enable;
}

void RenderInterface_SDL::SetScissorRegion(Rml::Rectanglei region)
{
    rect_scissor.x = region.Left();
    rect_scissor.y = region.Top();
    rect_scissor.w = region.Width();
    rect_scissor.h = region.Height();

    if (scissor_region_enabled)
        SDL_SetRenderClipRect(renderer, &rect_scissor);
}

Rml::TextureHandle RenderInterface_SDL::LoadTexture(Rml::Vector2i& texture_dimensions, const Rml::String& source)
{
    Rml::FileInterface* file_interface = Rml::GetFileInterface();
    Rml::FileHandle file_handle = file_interface->Open(source);
    if (!file_handle)
        return {};

    file_interface->Seek(file_handle, 0, SEEK_END);
    size_t buffer_size = file_interface->Tell(file_handle);
    file_interface->Seek(file_handle, 0, SEEK_SET);

    using Rml::byte;
    Rml::UniquePtr<byte[]> buffer(new byte[buffer_size]);
    file_interface->Read(buffer.get(), buffer_size, file_handle);
    file_interface->Close(file_handle);

    SDL_Surface* surface = SDL_LoadBMP_IO(SDL_IOFromMem(buffer.get(), buffer_size), true);
    if (!surface)
        return {};

    if (surface->format != SDL_PIXELFORMAT_RGBA32 && surface->format != SDL_PIXELFORMAT_BGRA32)
    {
        SDL_Surface* converted = SDL_ConvertSurface(surface, SDL_PIXELFORMAT_RGBA32);
        SDL_DestroySurface(surface);
        if (!converted)
            return {};
        surface = converted;
    }

    const size_t pixels_byte_size = static_cast<size_t>(surface->w) * static_cast<size_t>(surface->h) * 4;
    byte* pixels = static_cast<byte*>(surface->pixels);
    for (size_t i = 0; i < pixels_byte_size; i += 4)
    {
        const byte alpha = pixels[i + 3];
        for (size_t j = 0; j < 3; ++j)
            pixels[i + j] = byte(int(pixels[i + j]) * int(alpha) / 255);
    }

    SDL_Texture* texture = SDL_CreateTextureFromSurface(renderer, surface);
    texture_dimensions = Rml::Vector2i(surface->w, surface->h);
    SDL_DestroySurface(surface);

    if (texture)
        SDL_SetTextureBlendMode(texture, blend_mode);

    return reinterpret_cast<Rml::TextureHandle>(texture);
}

Rml::TextureHandle RenderInterface_SDL::GenerateTexture(Rml::Span<const Rml::byte> source, Rml::Vector2i source_dimensions)
{
    RMLUI_ASSERT(source.data() && source.size() == size_t(source_dimensions.x * source_dimensions.y * 4));

    SDL_Surface* surface = SDL_CreateSurfaceFrom(
        source_dimensions.x,
        source_dimensions.y,
        SDL_PIXELFORMAT_RGBA32,
        const_cast<Rml::byte*>(source.data()),
        source_dimensions.x * 4
    );
    if (!surface)
        return {};

    SDL_Texture* texture = SDL_CreateTextureFromSurface(renderer, surface);
    if (!texture) {
        SDL_LogError(SDL_LOG_CATEGORY_RENDER, "GenerateTexture failed (%dx%d): %s",
                     source_dimensions.x, source_dimensions.y, SDL_GetError());
    } else if (!SDL_SetTextureBlendMode(texture, blend_mode)) {
        SDL_SetTextureBlendMode(texture, SDL_BLENDMODE_BLEND);
    }

    SDL_DestroySurface(surface);
    return reinterpret_cast<Rml::TextureHandle>(texture);
}

void RenderInterface_SDL::ReleaseTexture(Rml::TextureHandle texture_handle)
{
    SDL_DestroyTexture(reinterpret_cast<SDL_Texture*>(texture_handle));
}
