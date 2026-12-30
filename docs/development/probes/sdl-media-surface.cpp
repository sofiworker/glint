#define SDL_MAIN_HANDLED

#include <SDL3/SDL.h>
#include <SDL3/SDL_main.h>

#include <algorithm>
#include <array>
#include <cstdio>
#include <vector>

static constexpr int WIDTH = 96;
static constexpr int HEIGHT = 54;

#define CHECK(expression)                                                        \
    do {                                                                         \
        if (!(expression)) {                                                     \
            std::fprintf(stderr, "FAIL line %d: %s (%s)\n", __LINE__, #expression, \
                         SDL_GetError());                                        \
            return false;                                                        \
        }                                                                        \
    } while (false)

static bool read_equals(SDL_Surface* surface, int x, int y, Uint8 expected_red,
                        Uint8 expected_green, Uint8 expected_blue,
                        Uint8 expected_alpha) {
    Uint8 red = 0;
    Uint8 green = 0;
    Uint8 blue = 0;
    Uint8 alpha = 0;
    if (!SDL_ReadSurfacePixel(surface, x, y, &red, &green, &blue, &alpha)) {
        std::fprintf(stderr, "FAIL reading renderer output (%s)\n", SDL_GetError());
        return false;
    }

    return red == expected_red && green == expected_green && blue == expected_blue &&
           alpha == expected_alpha;
}

static bool render_and_check(SDL_Renderer* renderer, SDL_Texture* texture, int x, int y,
                             Uint8 expected_red, Uint8 expected_green,
                             Uint8 expected_blue, Uint8 expected_alpha) {
    CHECK(SDL_SetRenderDrawColor(renderer, 0, 0, 0, 255));
    CHECK(SDL_RenderClear(renderer));
    CHECK(SDL_RenderTexture(renderer, texture, nullptr, nullptr));

    SDL_Surface* pixels = SDL_RenderReadPixels(renderer, nullptr);
    CHECK(pixels);
    const bool matches = read_equals(pixels, x, y, expected_red, expected_green,
                                     expected_blue, expected_alpha);
    SDL_DestroySurface(pixels);
    CHECK(matches);
    CHECK(SDL_RenderPresent(renderer));
    return true;
}

static bool run_driver(const char* requested_driver) {
    SDL_Window* window = SDL_CreateWindow("Glint SDL media-surface probe", WIDTH,
                                          HEIGHT, SDL_WINDOW_HIDDEN);
    CHECK(window);

    SDL_Renderer* renderer = SDL_CreateRenderer(window, requested_driver);
    CHECK(renderer);
    std::printf("driver=%s actual=%s\n", requested_driver,
                SDL_GetRendererName(renderer));

    const SDL_PixelFormatDetails* format =
        SDL_GetPixelFormatDetails(SDL_PIXELFORMAT_RGBA32);
    CHECK(format);

    std::vector<Uint32> still_pixels(static_cast<size_t>(WIDTH) * HEIGHT);
    for (int y = 0; y < HEIGHT; ++y) {
        for (int x = 0; x < WIDTH; ++x) {
            still_pixels[static_cast<size_t>(y) * WIDTH + x] =
                SDL_MapRGBA(format, nullptr,
                            static_cast<Uint8>(x * 255 / (WIDTH - 1)),
                            static_cast<Uint8>(y * 255 / (HEIGHT - 1)), 37, 255);
        }
    }

    SDL_Surface* still_surface = SDL_CreateSurfaceFrom(
        WIDTH, HEIGHT, SDL_PIXELFORMAT_RGBA32, still_pixels.data(), WIDTH * 4);
    CHECK(still_surface);
    SDL_Texture* still_texture = SDL_CreateTextureFromSurface(renderer, still_surface);
    CHECK(still_texture);
    CHECK(render_and_check(renderer, still_texture, WIDTH / 2, HEIGHT / 2,
                           static_cast<Uint8>((WIDTH / 2) * 255 / (WIDTH - 1)),
                           static_cast<Uint8>((HEIGHT / 2) * 255 / (HEIGHT - 1)),
                           37, 255));
    std::puts("still_image=PASS");

    SDL_Texture* video_texture = SDL_CreateTexture(
        renderer, SDL_PIXELFORMAT_RGBA32, SDL_TEXTUREACCESS_STREAMING, WIDTH, HEIGHT);
    CHECK(video_texture);

    const std::array<std::array<Uint8, 4>, 4> colors = {{
        {{220, 30, 40, 255}}, {{30, 210, 70, 255}},
        {{40, 80, 220, 255}}, {{200, 170, 30, 255}},
    }};
    std::vector<Uint32> frame_pixels(static_cast<size_t>(WIDTH) * HEIGHT);
    for (size_t index = 0; index < colors.size(); ++index) {
        const auto color = colors[index];
        const Uint32 packed = SDL_MapRGBA(format, nullptr, color[0], color[1], color[2],
                                          color[3]);
        std::fill(frame_pixels.begin(), frame_pixels.end(), packed);
        CHECK(SDL_UpdateTexture(video_texture, nullptr, frame_pixels.data(), WIDTH * 4));
        CHECK(render_and_check(renderer, video_texture, WIDTH / 2, HEIGHT / 2,
                               color[0], color[1], color[2], color[3]));
        std::printf("rgba8_video_frame_%zu=PASS\n", index);
    }

    SDL_Texture* nv12_texture = SDL_CreateTexture(
        renderer, SDL_PIXELFORMAT_NV12, SDL_TEXTUREACCESS_STREAMING, WIDTH, HEIGHT);
    CHECK(nv12_texture);
    std::vector<Uint8> luma(static_cast<size_t>(WIDTH) * HEIGHT);
    std::vector<Uint8> chroma(static_cast<size_t>(WIDTH) * (HEIGHT / 2));
    int previous_red = -1;
    for (const int level : {64, 128, 192}) {
        std::fill(luma.begin(), luma.end(), static_cast<Uint8>(level));
        std::fill(chroma.begin(), chroma.end(), static_cast<Uint8>(128));
        CHECK(SDL_UpdateNVTexture(nv12_texture, nullptr, luma.data(), WIDTH,
                                  chroma.data(), WIDTH));
        CHECK(SDL_SetRenderDrawColor(renderer, 0, 0, 0, 255));
        CHECK(SDL_RenderClear(renderer));
        CHECK(SDL_RenderTexture(renderer, nv12_texture, nullptr, nullptr));

        SDL_Surface* pixels = SDL_RenderReadPixels(renderer, nullptr);
        CHECK(pixels);
        Uint8 red = 0;
        Uint8 green = 0;
        Uint8 blue = 0;
        Uint8 alpha = 0;
        CHECK(SDL_ReadSurfacePixel(pixels, WIDTH / 2, HEIGHT / 2,
                                   &red, &green, &blue, &alpha));
        SDL_DestroySurface(pixels);
        CHECK(alpha == 255 && std::abs(static_cast<int>(red) - green) <= 3 &&
              std::abs(static_cast<int>(green) - blue) <= 3 && red > previous_red);
        previous_red = red;
        CHECK(SDL_RenderPresent(renderer));
        std::printf("nv12_video_frame_y_%d=PASS rgb=%u,%u,%u\n", level,
                    static_cast<unsigned>(red), static_cast<unsigned>(green),
                    static_cast<unsigned>(blue));
    }

    SDL_DestroyTexture(nv12_texture);
    SDL_DestroyTexture(video_texture);
    SDL_DestroyTexture(still_texture);
    SDL_DestroySurface(still_surface);
    SDL_DestroyRenderer(renderer);
    SDL_DestroyWindow(window);
    return true;
}

int main() {
    SDL_SetMainReady();
    if (!SDL_Init(SDL_INIT_VIDEO)) {
        std::fprintf(stderr, "FAIL SDL_Init (%s)\n", SDL_GetError());
        return 1;
    }

    const bool software = run_driver("software");
    const bool direct3d11 = run_driver("direct3d11");
    SDL_Quit();
    return software && direct3d11 ? 0 : 1;
}
