# Build image for the Linux binary and the Debian package.
# Built once; `packaging/linux/build-deb.sh` reuses it.
FROM rust:1-bookworm

# GPUI draws through Wayland or X11 and plays through ALSA, so the build needs
# the development headers of both systems.
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential pkg-config cmake clang libclang-dev libssl-dev \
    libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev \
    libx11-dev libx11-xcb-dev libxcb1-dev libxcb-render0-dev libxcb-shape0-dev \
    libxcb-xfixes0-dev libxcb-randr0-dev libxcb-xkb-dev libxrandr-dev libxi-dev libxcursor-dev \
    libfontconfig1-dev libfreetype6-dev libglib2.0-dev \
    libasound2-dev libpulse-dev libdbus-1-dev \
    libegl1-mesa-dev libgles2-mesa-dev libvulkan-dev mesa-vulkan-drivers \
    && rm -rf /var/lib/apt/lists/*
